//! Standalone types may be supplied after registry finalization. An empty
//! container cannot establish that its missing element has a defined type.
use super::*;

fn named(package: &str, name: &str) -> TypeDescriptor {
    TypeDescriptor::Named(TypeRef {
        package: package.into(),
        revision: 1,
        name: name.into(),
    })
}

#[test]
fn registered_field_depth_is_independent_of_the_borrowed_entry_point() -> Result<(), SchemaError> {
    let mut registry = SchemaRegistry::default();
    let mut definition = descriptor();
    definition.types[0].shape = TypeShape::Record {
        fields: vec![
            FieldDescriptor {
                name: "items".into(),
                ty: TypeDescriptor::List(Box::new(TypeDescriptor::U64)),
            },
            FieldDescriptor {
                name: "missing".into(),
                ty: TypeDescriptor::Option(Box::new(named("example", "Pair"))),
            },
        ],
    };
    let schema = definition.reference(&mut budget())?;
    registry.register(schema.clone(), definition, &mut budget())?;
    registry.finalize(&mut budget())?;
    let ty = named("example", "Pair");
    for (items, depth) in [(vec![], 2), (vec![NdfValue::U64(7)], 3)] {
        let record = Record {
            schema: schema.clone(),
            kind: "Pair".into(),
            fields: vec![NdfValue::List(items), NdfValue::None],
        };
        let typed = TypedValue::Record(record.clone());
        let value = NdfValue::Record(record);
        for limit in [depth - 1, depth] {
            let limits = Limits {
                depth: limit,
                ..budget().limits()
            };
            let mut structural = Budget::new(limits);
            let mut borrowed = Budget::new(limits);
            let expected = (limit < depth).then_some(SchemaError::Stopped(StopReason::DepthLimit));
            assert_eq!(
                registry.validate(&ty, &value, &mut structural).err(),
                expected
            );
            assert_eq!(
                registry.validate_typed(&typed, &mut borrowed).err(),
                expected
            );
            assert_eq!(structural.usage().depth, borrowed.usage().depth);
            assert_eq!(structural.usage().nodes, borrowed.usage().nodes);
        }
    }
    Ok(())
}

#[test]
fn absent_children_do_not_hide_unknown_types() -> Result<(), SchemaError> {
    let (registry, _) = registry()?;
    for (package, name, reason) in [
        ("unknown", "Pair", SchemaError::UnknownSchema),
        ("example", "NotPair", SchemaError::UnknownType),
    ] {
        for (ty, value) in [
            (
                TypeDescriptor::Option(Box::new(named(package, name))),
                NdfValue::None,
            ),
            (
                TypeDescriptor::List(Box::new(named(package, name))),
                NdfValue::List(vec![]),
            ),
            (
                TypeDescriptor::Option(Box::new(TypeDescriptor::List(Box::new(named(
                    package, name,
                ))))),
                NdfValue::Some(Box::new(NdfValue::List(vec![]))),
            ),
            (
                TypeDescriptor::List(Box::new(TypeDescriptor::Option(Box::new(named(
                    package, name,
                ))))),
                NdfValue::List(vec![NdfValue::None; 8]),
            ),
        ] {
            assert_eq!(
                registry.validate_type(&ty, &mut budget()).err(),
                Some(reason.clone())
            );
            assert_eq!(
                registry.validate(&ty, &value, &mut budget()).err(),
                Some(reason.clone())
            );
        }
    }
    Ok(())
}

#[test]
fn missing_type_suffix_is_checked_once_at_the_actual_depth() -> Result<(), SchemaError> {
    let (registry, schema) = registry()?;
    let ty = TypeDescriptor::List(Box::new(TypeDescriptor::Option(Box::new(
        TypeDescriptor::List(Box::new(named("example", "Pair"))),
    ))));
    let empty = NdfValue::List(vec![NdfValue::None]);
    let mut single = budget();
    registry.validate(&ty, &empty, &mut single)?;
    assert_eq!(single.usage().depth, 4);
    assert_eq!(single.usage().nodes, 2);
    let mut many = budget();
    registry.validate(&ty, &NdfValue::List(vec![NdfValue::None; 1024]), &mut many)?;
    assert_eq!(many.usage().work, single.usage().work + 1023);
    assert_eq!(many.usage().nodes, 1025);
    assert_eq!(many.usage().allocation_units, 0);

    // The check of a missing child never substitutes for checking a present one.
    let pair = NdfValue::Record(Record {
        schema,
        kind: "Pair".into(),
        fields: vec![
            NdfValue::Integer(Integer::from(7_u64)),
            NdfValue::Bool(false),
        ],
    });
    let present = NdfValue::Some(Box::new(NdfValue::List(vec![pair])));
    for values in [
        vec![NdfValue::None, present.clone()],
        vec![present, NdfValue::None],
    ] {
        assert_eq!(
            registry
                .validate(&ty, &NdfValue::List(values), &mut budget())
                .err(),
            Some(SchemaError::WrongType)
        );
    }
    for (limits, reason) in [
        (
            Limits {
                depth: 3,
                ..budget().limits()
            },
            StopReason::DepthLimit,
        ),
        (
            Limits {
                work: single.usage().work - 1,
                ..budget().limits()
            },
            StopReason::WorkLimit,
        ),
    ] {
        let mut stopped = Budget::new(limits);
        assert_eq!(
            registry.validate(&ty, &empty, &mut stopped).err(),
            Some(SchemaError::Stopped(reason))
        );
        assert_eq!(stopped.poll(), Err(reason));
    }
    Ok(())
}
