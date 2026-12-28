use super::{Sink, emit};
use crate::WireError;
use alloc::vec::Vec;
use nepl3_core::{
    budget::{Budget, Resource, StopReason},
    source::Digest,
    value::NdfValue,
    value_codec::CanonicalDigestInput,
};
use sha2::{Digest as _, Sha256};

#[cfg(test)]
mod tests;

struct State {
    hash: Option<Sha256>,
    digest: Option<Digest>,
}

/// A call-local membership filter. The bits never enter the encoded data.
/// Equal references have the same variant throughout this immutable traversal.
#[derive(Default)]
struct RequestedKinds(u16);

impl RequestedKinds {
    fn bit(value: &NdfValue) -> u16 {
        match value {
            NdfValue::Unit => 1,
            NdfValue::Bool(_) => 1 << 1,
            NdfValue::U64(_) => 1 << 2,
            NdfValue::Integer(_) => 1 << 3,
            NdfValue::Rational(_) => 1 << 4,
            NdfValue::Text(_) => 1 << 5,
            NdfValue::Bytes(_) => 1 << 6,
            NdfValue::List(_) => 1 << 7,
            NdfValue::None => 1 << 8,
            NdfValue::Some(_) => 1 << 9,
            NdfValue::Record(_) => 1 << 10,
            NdfValue::Variant(_) => 1 << 11,
        }
    }

    fn include(&mut self, value: &NdfValue, b: &mut Budget) -> Result<(), WireError> {
        b.charge(Resource::Work, 1)?;
        self.0 |= Self::bit(value);
        Ok(())
    }

    fn may_contain(&self, value: &NdfValue, b: &mut Budget) -> Result<bool, WireError> {
        b.charge(Resource::Work, 1)?;
        Ok(self.0 & Self::bit(value) != 0)
    }
}

struct Batch<'a, 'v> {
    kinds: Option<RequestedKinds>,
    inputs: &'a [CanonicalDigestInput<'v>],
    // Addresses identify live immutable references only within this call.
    // They never enter CBOR, hashes, schema data, or persistent cache state.
    index: Vec<(usize, usize)>,
    states: Vec<State>,
    active: Vec<usize>,
    scopes: Vec<usize>,
}

fn storage<T>(count: usize, b: &mut Budget) -> Result<Vec<T>, WireError> {
    let bytes = count
        .checked_mul(core::mem::size_of::<T>())
        .filter(|n| *n <= isize::MAX as usize)
        .ok_or_else(|| b.stop(StopReason::AllocationLimit))?;
    b.charge(Resource::AllocationUnits, bytes as u64)?;
    Ok(Vec::with_capacity(count))
}

fn bound(index: &[(usize, usize)], address: usize, b: &mut Budget) -> Result<usize, WireError> {
    // Charge the element-count search bound before comparisons. Pointer order
    // varies with allocation layout; logical Usage must not depend on it.
    b.charge(
        Resource::Work,
        (usize::BITS - index.len().leading_zeros()) as u64,
    )?;
    let (mut start, mut end) = (0, index.len());
    while start < end {
        let middle = start + (end - start) / 2;
        if index[middle].0 < address {
            start = middle + 1;
        } else {
            end = middle;
        }
    }
    Ok(start)
}

impl Sink for Batch<'_, '_> {
    fn enter(&mut self, value: &NdfValue, b: &mut Budget) -> Result<bool, WireError> {
        // A missing kind excludes this node from the request index only.
        // Its bytes still feed enclosing scopes, and emit visits all children.
        if let Some(kinds) = &self.kinds
            && !kinds.may_contain(value, b)?
        {
            return Ok(false);
        }
        let address = core::ptr::from_ref(value).addr();
        let start = bound(&self.index, address, b)?;
        let mut count = 0;
        let mut position = start;
        loop {
            // Charge every equal-entry probe and the terminal probe, even
            // when this address sorts after the last slot. Usage must not
            // depend on allocation layout or an in-bounds final comparison.
            b.charge(Resource::Work, 1)?;
            let Some(&(candidate, request)) = self.index.get(position) else {
                break;
            };
            if candidate != address {
                break;
            }
            position += 1;
            let state = &mut self.states[request];
            if state.digest.is_some() {
                continue;
            }
            if state.hash.is_some() {
                return Err(WireError::InvalidType);
            }
            let domain = self.inputs[request].domain;
            b.charge(Resource::Work, domain.len() as u64)?;
            let mut hash = Sha256::new();
            hash.update(domain);
            state.hash = Some(hash);
            self.active.push(request);
            count += 1;
        }
        if count > 0 {
            b.charge(Resource::Work, 1)?;
            self.scopes.push(count);
        }
        Ok(count > 0)
    }

    fn leave(&mut self, b: &mut Budget) -> Result<(), WireError> {
        let count = self.scopes.pop().ok_or(WireError::InvalidType)?;
        for _ in 0..count {
            b.charge(Resource::Work, 1)?;
            let request = self.active.pop().ok_or(WireError::InvalidType)?;
            let state = &mut self.states[request];
            let hash = state.hash.take().ok_or(WireError::InvalidType)?;
            state.digest = Some(Digest(hash.finalize().into()));
        }
        Ok(())
    }

    fn write(&mut self, bytes: &[u8], b: &mut Budget) -> Result<(), WireError> {
        // One encoding traversal feeds every active enclosing/selected hash.
        b.charge(Resource::Work, bytes.len() as u64)?;
        for &request in &self.active {
            b.charge(Resource::Work, 1)?;
            b.charge(Resource::Work, bytes.len() as u64)?;
            self.states[request]
                .hash
                .as_mut()
                .ok_or(WireError::InvalidType)?
                .update(bytes);
        }
        Ok(())
    }
}

pub(crate) fn digests(
    inputs: &[CanonicalDigestInput<'_>],
    b: &mut Budget,
) -> Result<Vec<Digest>, WireError> {
    b.poll()?;
    let count = inputs.len();
    let mut batch = Batch {
        kinds: (count > 1).then(RequestedKinds::default),
        inputs,
        index: storage(count, b)?,
        states: storage(count, b)?,
        active: storage(count, b)?,
        scopes: storage(count, b)?,
    };
    let mut result = storage(count, b)?;
    for (request, input) in inputs.iter().enumerate() {
        b.charge(Resource::Work, 1)?;
        b.charge(Resource::OutputBytes, 32)?;
        if let Some(kinds) = &mut batch.kinds {
            kinds.include(input.value, b)?;
        }
        let address = core::ptr::from_ref(input.value).addr();
        let position = bound(&batch.index, address, b)?;
        // An insertion can shift every existing slot. Precharge that bound,
        // independently of this allocation's position in address order.
        b.charge(Resource::Work, batch.index.len() as u64)?;
        batch.index.insert(position, (address, request));
        batch.states.push(State {
            hash: None,
            digest: None,
        });
    }
    for (request, input) in inputs.iter().enumerate() {
        b.charge(Resource::Work, 1)?;
        if batch.states[request].digest.is_none() {
            emit(input.value, &mut batch, b)?;
        }
    }
    for state in batch.states {
        b.charge(Resource::Work, 1)?;
        result.push(state.digest.ok_or(WireError::InvalidType)?);
    }
    Ok(result)
}
