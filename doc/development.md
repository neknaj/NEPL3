# 開発と検査

この文書は現在の開発操作を案内します。編集先は [canonical registry](canonical.json)、必要な成果物は [タスク定義](../design/tasks.json)、必須受入群・targetは [受入catalog](../design/acceptance.json) で確認します。

- 初回準備と基本検査: [ローカル環境](#ローカル環境)。
- 文書変更: [文書生成と初期Pages公開](#文書生成と初期pages公開)、[ページ集合と移行候補](#ページ集合と移行候補)。
- 提出・統合: [branchとPRの統合手順](#branchとprの統合手順)、[実装と独立レビュー](#実装と独立レビュー)。
- target別の保証範囲: [Portable execution CI](#portable-execution-ci)。過去の停止理由と現在の実行構成は分けて読みます。

編集中は変更を再現する局所試験を使い、提出前に影響する契約・生成物・targetを検査します。下記の全体検査一覧とCIの必須条件は維持し、部分試験を正式受入の代用にしません。

## ローカル環境

[rust-toolchain.toml](../rust-toolchain.toml) に固定したRustと、Gitを使用します。rustupはworkspace内で指定toolchainを選びます。`cargo` の各コマンドはリポジトリrootで実行してください。`Cargo.lock` は管理対象で、CIでは `--locked` を使います。

Doc inventoryの明示的なbaseline監査は固定commitのGit objectを必要とします。通常の `check` からは分離しており、監査時だけbaselineを取得します。object不在を監査成功としてskipしません。source archive単体にはこの履歴が含まれません。

開発toolchainは1.97.0、現時点で宣言・検査するMSRVは1.97です。元設計の「1.85以上」は選定可能な下限であり、1.85での実行証拠を意味しません。初期段階では実際に検査するtoolchainとMSRVを一致させ、未検証の旧版対応を広告しない方針を採ります。将来MSRVを変更するときはCargo.toml、toolchainとCIの検査対象を合わせて見直します。

Pythonの開発ツールにはPython 3.13を使用する。仮想環境を作成し、`tools/typing/requirements.txt`、`tools/extensions/requirements.txt`、`tools/audit/doc_html/requirements.txt` の固定依存を導入する。型検査器は開発専用の依存として `tools/typing/requirements.txt` で管理する。

`pyproject.toml` のbasedpyright設定は、試験を含む `tools/` の全Pythonを `all` モードで検査する。仮想環境のPythonと型検査器を使用し、別の環境から起動する場合は `basedpyright --pythonpath <仮想環境のPython>` で対象を指定する。警告・エラーは失敗として扱う。repository検査は、管理対象のPythonが検査範囲内にあり、隠しディレクトリや仮想環境の自動除外に含まれないことも確認する。

JSON・TOMLの入力検証は `tools/serialization/`、文法の型付き定義は `tools/catalog/` が担当する。監査は `tools/audit/`、生成は `tools/generate/`、bootstrapは `tools/bootstrap/`、実行環境との接続は `tools/emulators/`、証拠収集は `tools/evidence/`、外部consumerの検査は `tools/extensions/`、サイト公開は `tools/site/` が担当する。外部入力を検証して型付きの値へ変換し、各責務の内部処理へ渡す。

仮想環境を有効にした後、次を実行する。ブラウザを使用する試験では、別途 `python -m playwright install` で対応ブラウザを導入する。

```sh
python -m pip install -r tools/typing/requirements.txt -r tools/extensions/requirements.txt -r tools/audit/doc_html/requirements.txt
basedpyright
python -m unittest tools.serialization.test_json tools.serialization.test_toml tools.catalog.test_forms tools.generate.test_adapters tools.extensions.test_cargo tools.extensions.test_execution tools.audit.allocation.test_run tools.audit.math.test_visual tools.audit.math.test_annotations
```

テキストはUTF-8、通常はLFです。PowerShellのファイルI/Oでは `Get-Content -Encoding UTF8`、`Set-Content -Encoding UTF8` など、encodingを明示します。source位置試験のfixtureと取り込み元の証拠ファイルは元byte列を維持します。

```sh
rustup show active-toolchain
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked -p nepl3-tools -- check
cargo run --locked -p nepl3-tools -- tasks --check
python tools/audit/structure.py
python -m unittest discover -s tools/audit -p test.py
python tools/audit/allocation/run.py
python tools/generate/grammar.py
python tools/generate/doc.py
python tools/generate/math.py
python -m unittest discover -s tools/bootstrap -p test_grammar.py
```

allocation検査は [単体probe](../tools/audit/allocation/probe.rs) の呼出し区間で実際の割当を計測します。SourceMapが予算ゼロを返す前にsource IDを複製したR020は、返却値と論理的な使用量だけの試験では捕捉できません。このため計測器に限定したGlobalAlloc wrapperのunsafeを開発用途で監査します。unsafeは同じpointer/layoutをSystem allocatorへ転送する箇所だけとし、計測counterは割当を伴わないatomic操作です。coreと通常workspaceの `unsafe_code = "forbid"` は維持し、productionへ計測器を依存させません。

同じ計測器はR037のSourceStore.applyも検査します。100000byteのSourceIdを持つ編集に対し、AllocationUnits=0で停止するまでに実割当がないことを要求します。共有SourceAdmission、全削除の入力入場、複数sourceの原子性と再試行は別のproduction API試験で検証します。古いapply署名はadmissionを受け取らないため、旧版の元反例と現行probeのAPI差を区別して記録します。

[driver](../tools/audit/allocation/run.py) は固定toolchainの `cargo build --locked` が出力するJSONから対象coreのartifactを一意に取得し、同じtoolchainのrustcで一時実行ファイルを作ります。既存workspaceのlint設定を変更せず、この独立した開発計測器にだけ上記の範囲を適用します。意図的な割当のpositive controlを先に検査し、入力構築・表示・返却値のdropを計測区間から外します。失敗・runner不在・artifactの曖昧さは非0終了であり、未実行を成功へ読み替えません。通常native CIでもこのコマンドを実行し、単なる任意の手元確認にはしません。計測はこの具体的な先行割当の回帰を捕捉するもので、一般の物理メモリ上限やWASIでの実測を保証しません。

APIドキュメントも警告をエラーとして検査します。

```powershell
$env:RUSTDOCFLAGS = '-D warnings'
cargo doc --workspace --no-deps --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo doc failed' }
```

PowerShellではnative commandの失敗がスクリプトを自動停止させるとは限りません。複数コマンドを自動化するときは、各終了コードを検査してください。POSIX shellでは `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked` と実行できます。

タスクを変更したときは正本の `design/tasks.json` を編集し、生成後の差分を確認します。

```sh
cargo run --locked -p nepl3-tools -- tasks --write
cargo run --locked -p nepl3-tools -- tasks --check
git diff --check
git diff
```

`check` はリポジトリ内の設計metadataと実際のworkspaceの整合を検査します。言語処理系の代用ではなく、登録されたruntime受入試験を実行するコマンドでもありません。`implementation-status.json` の状態は実際の実行証拠に基づいて更新します。

共通型を変更したときは `cargo run --locked -p nepl3-tools -- foundation --write` で実際のpackage descriptorを生成します。`check` は正本との一致に加え、production core registryによるdigest照合・参照finalizeも行います。通常buildからschema生成を呼ぶbuild.rsは置きません。

SchemaDescriptorの型付き交換は `FoundationValueCodec::encode_schema_descriptor` / `decode_schema_descriptor` から利用できる。実装はwireの値codecを共有し、CBORへの往復変換を挟まない。受信時にはhostが選んだSchemaRefを必須とし、登録済みfoundation schemaによる表現検査、descriptorの名前・重複・深さの検査、package・revision・digestの一致を確認する。既存のbyte codecも同じ検査を使う。交換の成功はschemaの登録、記述された依存先の解決、実行権限の付与を意味しない。外部のFoundationValueCodec実装にもこの明示的な境界の実装が必要になる。


reader包絡の正本は `interfaces/reader.json` です。変更時は `cargo run --locked -p nepl3-tools -- reader --write` でproductionの登録コードを生成します。参照するfoundation型と合わせたregistryのfinalizeを検査し、VMのstate・request・continuation型と同じ変更で同期します。

Grammarの型付きconstructor arenaは `design/forms.json` から `python tools/generate/grammar.py --write` で明示生成します。この生成物は構文shapeの投影であり、reader/binding/style/extensionを含むLanguagePackageをforms表だけから作るものではありません。初回seed入力adapterの `tools/bootstrap/grammar.py` は完全なsyntax.neplgを読み、元bytes/digest、constructor/literal/listのUTF-8 byte範囲と全metadataを保持したASTを出します。ASCII識別子のseed用部分集合に限定し、TextではNEPL3のescapeを使いJSON固有escapeを拒否します。これはproduction parserやbootstrap合格の代わりではなく、実Grammar compilerへの初期入力を用意する開発host処理です。P1/P2はproduction reader/engineで同じsourceを読み直して比較します。

CIのWASI jobはSHA-256を固定したWasmtime 44.0.1で実装済みcoreの実試験を実行し、browser向けWasmのcompileも行います。ローカルでは `CARGO_TARGET_WASM32_WASIP2_RUNNER` を `wasmtime run` とし、`cargo test --locked -p nepl3-core -p nepl3-reader -p nepl3-wire -p nepl3-engine -p nepl3-grammar-core -p nepl3-doc-core -p nepl3-sentence-core -p nepl3-math-core -p nepl3-markup -p nepl3-doc-html --target wasm32-wasip2 -- --test-threads=1` を実行します。browser targetのcompile成功はブラウザ上の実行・描画試験を意味しません。

providerのstream transportは `cargo test --locked -p nepl3-provider` で検査する。WASIでは同じコマンドに `--target wasm32-wasip2` を追加する。frameの分割転送、切断、長さ制限、codecとI/Oの停止、Close後の再利用拒否、schema交換を対象とする。

Replyの受信から意味検査までを一つの累積Budgetで実行するhostは `Connection::receive_reply_with_budget` を使用する。
transportのdecodeと操作応答の検査は同じBudgetを順に使用し、先行消費・残量・停止理由を維持する。受信後に検査用の残量を新設しない。
request ID・方向・保存context・診断source権限の検査と失敗時の接続閉鎖は、従来の二Budget版 `receive_reply` と共有する。
remote実行Usageの精算、生成sourceの追加認可、request lifetimeの確定はこのAPIの対象外である。
局所試験は `cargo test --locked -p nepl3-provider --test transport reply::budget::` とし、先行Workありの厳密残量・1不足・取消・不正応答を検査する。

Replyの追加sourceを検査するhostは、任意選択の `Connection::receive_pending_reply` を使用できる。
最初の段階は構造検査済みrequest IDだけを公開し、元のregistry・SourceAdmission・Budgetを保持する。
`finish_with` は保存済み要求のIDと選択操作の出力型を照合してから、Completeまたは存在するpartialのsource検査callbackを一度だけ呼ぶ。
callbackが返すSourceStoreはReportをdecodeするための明示的なclosureであり、実行権限を追加しない。
Awaitとpartialのない応答ではcallbackを呼ばず、元のclosureを使用する。Await内の子要求のsourceは外側のReportへ流用しない。
受信開始前に接続を閉状態へ移し、finish成功後だけ再開する。失敗・panic・未完了receiptの破棄・forgetは閉状態を保つ。
Readerの意味検査、request lifetimeの確定、生成sourceの認可、remote Usageの検証、子processの終了・回収はhostの後続責務であり、このAPIでは実行しない。
既存のreceive系APIは変更しない。局所試験は `cargo test --locked -p nepl3-wire --test operation pending::` と `cargo test --locked -p nepl3-provider --test transport reply::pending::` で実行する。

Readerの生成sourceを持つReportの境界は `cargo test --locked -p nepl3-reader --test runtime framed::` で検査する。実際のReaderSessionが保存したRead要求に対し、Unicode生成sourceを参照する診断をframed CBORで受け取り、pending replyのsource入場、内外Reportの照合、ReaderSessionの再開までを同一process内で接続する。生成sourceを追加しない受信、payloadのsource宣言欠落、内外Reportの不一致は拒否し、Reader側のpending slotを保持する。これは共有Budget下のterminal Readの回帰であり、process間実行、transport Connection、remote Usageの認証、正式受入の完了を示すものではない。WASIでは同じコマンドへ `--target wasm32-wasip2 -- --test-threads=1` を追加する。

nativeの依存操作schedulerは `cargo test --locked -p nepl3-suite --test dispatch` で検査する。WASIでは `--target wasm32-wasip2 -- --test-threads=1` を追加する。schedulerは明示的なframe列でInvoke・依存要求・Resumeを逐次実行し、同じ実行Budgetへ祖先の上限と深さを適用する。要求ごとのsource権限、循環検出、Invalidのpartialと診断、停止後のcallback抑止、取消を検査する。追加生成sourceの認可・登録とprocess間の総予算管理は後続の実装範囲である。T11・T12は段階実装中であり、正式受入の状態は `implementation-status.json` のacceptanceを参照する。

nativeの `cargo test --locked -p nepl3-provider --test process_protocol` は、実processのstdin/stdoutでschemaを取得し、Invoke・Await・Resumeの結果とUnicode診断をnative経路と比較する。schema不足・identity不一致・応答前EOFと、Await中のCancelも検査する。このtest targetは専用harnessを使い、protocol用stdoutへテストランナーの表示が混入することを防ぐ。WASIではOS process試験を明示的にskipする。一般的なhost scheduler、process間の総予算管理、全providerの互換性は継続する実装・受入範囲である。

Readerのterminal応答については、`portable::read::reply_source_closure` が明示的なsource集合だけを先に検査する。
`ReaderSession::pending_read` が発行するcontextと、同じBudget・SourceAdmissionを渡す。保存済み要求・現在の採用済みsource・応答の宣言を統合し、codecの無関係なambient sourceは取り込まない。
この成功はcursor・state・mapping・Report・Usageや、transport要求IDとsession slotの対応の承認を意味しない。完全な `reply_from_value` / `operation::from_reply` とresume時の検査は引き続き必要である。
失敗後も入場済みidentityと消費量を保持し、pending slotは消費しない。remote計測値の認証、producer側の変換、process接続全体は別の未完了範囲とする。

Sentenceの統合経路は `cargo test --locked -p nepl3-tools --test sentence --target wasm32-wasip2 -- --test-threads=1` で実行します。独立LanguagePackageのsurface compile、ReaderSession/provider、literalのportable受渡し、位置付き診断・停止、Doc bridgeを対象とし、Sentence core単体試験と区別します。nativeではworkspace試験に含み、WASIでも同じ入口を実行します。

Binding の fixture と Python seed adapter の一致確認は子processを起動する native host 専用試験です。native の通常試験で実行し、Wasm target ではその host 試験だけを型条件で除外します。同じ fixture を使う production compile・parse・analyze・portable codec の試験は `cargo test --locked -p nepl3-tools --test grammar binding:: --target wasm32-wasip2 -- --test-threads=1` でも実行します。host 試験を WASI へ誤って含めた初回失敗は対象選択の失敗として記録し、後の runtime 試験成功へ読み替えません。

Doc は `cargo test --locked -p nepl3-doc-core` と `cargo test --locked -p nepl3-tools --test doc` で検査します。後者は実4言語文法のcompile、ParseSession、Doc provider/prefix lowerを通します。同じ試験は `cargo test --locked -p nepl3-tools --test doc --target wasm32-wasip2 -- --test-threads=1` で実行します。元sourceとPython seed adapterの一致確認1件、およびhostのfile入力・resource出力・alias不正時の出力抑止を扱う3件はnative専用です。Docの進行中の範囲と未接続操作は [段階実装](progress/doc-runtime.md) を参照してください。

Math は `cargo test --locked -p nepl3-math-core` と `cargo test --locked -p nepl3-tools --test math` で検査します。後者は実文法のcompile・ParseSessionからMathの表記を保持するlowerを通し、同じ元入力でWASIも実行します。構造検査と数値演算の個別試験から、式全体の評価・束縛・印字の完成を推定しません。[段階実装](progress/math-runtime.md)に検証済みの範囲と残りを記録します。

タスクのacceptance参照はcoverageを示します。T16以外のタスクは自身の成果物・scope付き証拠・依存完了・設計blocker解消で判定し、後段を含む試験群全体の合格は別に記録します。証拠にはtask ID、検査対象、コマンド、target、結果、未検証範囲を残します。T16の完了には登録された全必須群のpassedが必要です。

scope付き証拠は `conformance/results/` 以下へ型付きJSONで保存する。原logはCI artifactまたは外部保存先から `dist/evidence/` へ取得し、検証時にSHA-256を照合する。in-progressの段階記録には、Git revision・path・SHA-256を持つ `nepl3.stage-history/1` を使用できる。completeには次のTaskEvidenceを要求する。例の検査名・コマンド・target・未検証部分を実際の結果に対応させ、実行を確認してから状態を更新する。

```json
{
  "task_id": "T01",
  "checks": ["実際に検査したsource契約の条件"],
  "commands": ["実際に成功した検査コマンド"],
  "targets": ["実際のtarget triple"],
  "result": "passed",
  "excluded_acceptance_portions": ["E03/E04の未実装のエディタ操作"]
}
```

群全体のpassedは別のAcceptanceEvidenceを使用します。必須群・targetは [design/acceptance.json](../design/acceptance.json)、形式は [証拠schema](../interfaces/acceptance-evidence.schema.json) に従います。scope付きTaskEvidenceを群全体の成功証拠として流用しません。現在の入力identityは次の操作で取得します。

```sh
cargo run --locked -p nepl3-tools -- evidence identity
cargo run --locked -p nepl3-tools -- evidence identity --commit <40-hex-commit>
```

identity profileは `nepl3.repository-inputs/1` です。Gitから見える非ignoreファイルをpathのUTF-8 byte順で並べ、implementation-status.json、conformance/results/、生成tasks/を除外します。source digestはこの集合全体、spec digestはそのうちdoc/spec/、interfaces/、design/を対象にします。各入力はdomain文字列 `nepl3.repository-inputs/1`、zero byte、`source` または `spec`、zero byteで開始し、各pathの長さ（u64 big-endian）・UTF-8 path・内容長（u64 big-endian）・元byte列を順にSHA-256へ入力します。

`--commit` はローカルに存在する固定commitのGit blobを同じprofileで検査する。branch名・短縮ID・tag/tree/blobのIDは受け付けない。過去のsourceをcheckoutしたり実行したりせず、replace refとpartial cloneの自動取得を無効にする。working treeやindexの未保存変更は固定commitの結果へ混入しない。各blobは1 MiB以下、tree列挙は8 MiB以下、対象file数は16,384以下とし、symlink・submodule・不正なpathを拒否する。元byte列を直接読むため、clean checkoutとの照合には引き続き同じ属性・改行条件が必要になる。

この操作は検査対象の同一性を求めるだけであり、CI実行事実の認証、artifact取得、log復元、受入状態の更新を行わない。保存先のlocator・期限検査と、同一identityの全必須targetの実行証拠は別途必要となる。

CIと同じ.gitattributesに従うfresh checkoutで通常ファイルをLFにそろえ、実際に検査したtreeからidentityを取得します。digest処理自体は改行・BOM・Unicodeを正規化しません。source位置fixtureや保存資料の元byte列を変えてdigestを合わせることは禁止です。

証拠は同じdesign revisionとsource/spec digest、群ID、必須target、実行結果、log digestへ照合します。改変した証拠・別ID・古い版・未実行targetをpassedとして受理しません。形式検査だけで試験の正しさを証明した扱いにせず、期待値とlogの独立レビューを行います。

実行証拠は `kind: command` としてコマンド、終了コード、runner/tool版を記録します。人による意味レビューは `kind: review` としてreviewer、独立性、scope、approved/rejectedを記録し、架空のコマンドを作りません。catalogのtarget種別と一致させ、非空の.txt/.log記録とSHA-256を添付します。詳細な必須fieldは証拠schemaに従います。

## 文書生成と初期Pages公開

初期Pages公開は `.github/workflows/pages.yml` が担当します。main pushのCI成功後、
そのrunのDoc site・検査report・元tarを取得し、commit/manifest/内容一致を再検査して公開します。
検査済みsiteのfile byte列を公式upload-pages-artifactで梱包します。CI tarは照合用に保持し、
Pages輸送tarと同一byteとは扱いません。初回の独自tar直接uploadはPages側でdeployment_failedとなりました。
tar entryの先頭`./`等の形式差が疑われるため、輸送を公式actionへ委譲します。HTMLは再buildしません。
公開後のHTTP smoke失敗はworkflow失敗として記録します。LKG/journalによる自動復旧は未提供です。
Markdown/NEPL3d混在公開は正本移行を支える段階であり、全ページ移行やT19/T20完成を意味しません。

`cargo run --locked -p nepl3-tools -- site build site/config.json dist/site` は、
登録済みDoc正本のHTMLに静的な索引を付け、新規ディレクトリへ一式を生成します。
追跡済みの設定とcleanな入力checkoutを要求し、生成中にHEADや入力の変更を検出した場合は出力しません。
`build.json` のsource commitは入力checkout、rendererは実行したbinaryのSHA-256と
そのbuild時のrustcを別々に記録します。binaryのsource commitを入力checkoutから推定しません。
CIでは同じcheckoutからbuildしたbinaryと生成ログを結び付けて保管します。
埋込template・CSSとcheckoutの不一致も拒否します。toolsのbuild.rsはcompiler識別のみを行い、
文書生成やGrammar compileを実行しません。
現在の入口は登録済みDocページ、未移行のMarkdown仕様書、`site/examples.json`の原文例を含むdocs-only生成です。
原文の配布byte・Profile・digestは同じcheckoutと照合し、表示から例を実行しません。
仕様書以外の未移行文書・rustdoc・実行例の操作結果を含む統合、
公開後smokeと復旧を含むPages配信、T19/T20全体の完了は別途検証します。

`python tools/site/payload.py dist/site dist/pages.tar --manifest-sha256 <検査済みmanifestのSHA-256>`
は、検査対象と同じfile集合・byte列を確認し、HTMLを再生成せずPages用のtarへ固定します。
CIは実ブラウザ検査のreportからdigestを渡し、元site・tar・receiptを同じartifactに保存します。
tar内の順序・時刻・所有者・modeは固定し、リンク（Windows junctionを含む）、読取り失敗、
未登録file、改変、上限超過を拒否します。出力先は入力siteの外にある新規fileに限ります。
receiptの `publication_verified` はfalseです。この梱包だけでは公開確認やLKG昇格になりません。
境界試験は `python -m unittest discover -s tools/site -p 'test_*.py'` で実行します。

復旧用の `tools/site/recovery.py` は、別途確認したLKGのtar/manifest digestと取得した元tarの
byte列を受け取ります。ファイルシステムへ展開せず、各member・manifest・file集合の衝突・
内容・上限を検査し、元byte列をそのまま返します。圧縮wrapperは取得側で分離し、原tarの
identityと混同しません。canonical tarとの比較は検査であり、比較用の再serialize結果を
復旧出力として使いません。保存物のimmutability、現在の公開対象、journalの復旧許可は
別途検査が必要です。通常CIには保存済みの実Doc tarを用いた回帰試験も含めます。

`python tools/site/smoke.py dist/site https://neknaj.github.io/NEPL3/ --manifest-sha256 <検査済みdigest>`
は、docs-only成果物とHTTPS応答のbyte列、HTML/CSSのMIME、directory indexと未知routeの404を
照合します。build identityを前後で取得し、redirectや内容の混在を拒否します。
`.nojekyll` は公開内容ではなく配信制御fileとして照合対象から外し、結果にも記録します。
socket timeoutに加えて外側processを最大300秒で終了させ、失敗時は非zero終了と理由を返します。
`--local-http` は明示port付き127.0.0.1だけで利用でき、結果はlocal試験として区別します。
このHTTP照合は公開smokeの一部であり、Pages API/journalの現行deployment、実browser表示、
全cacheの原子的切替やLKGを証明しません。publisherはそれぞれの証拠を別途照合します。

受入群の文書検査は、Markdownの本文・箇条書きの行頭にあるplainな `A01:` 型の定義を読みます。
escapeや文字参照をdecodeした表示上のprefixを使うため、nepldから生成した `- A01\:` も
同じ定義として扱います。見出し・引用・code・HTML・表・脚注や文中の単なる言及は定義にしません。
ID自体をlinkや強調で組み立てず、説明部分に必要な注釈・code・linkを配置してください。
inline HTMLを含む段落では、タグの後の改行から定義の抽出を再開しません。
次の独立した段落・list itemから再開し、非表示span中のIDを定義と誤認するのを避けます。
重複定義を拒否し、catalogとの集合一致と全required条件の検査は維持します。

`doc/canonical.json` に登録された仕様はnepldを編集します。生成Markdownを直接変更しないでください。
`cargo run --locked -p nepl3-tools -- doc-canonical --check` はproduction APIで再生成して差分を検査します。
更新時は `doc-markdown annotated` で新しい一時ファイルへ生成し、差分をレビューして既存のprojectionへ反映します。
ページ間リンクを持つ `nepl3-tools.markdown-annotated-pages/4` の登録後は、
`cargo run --locked -p nepl3-tools -- doc-canonical markdown dist/canonical-markdown` で全登録ページを
新規ディレクトリへ生成します。参照先・別ページのaliasも同じ入力集合に含め、旧rendererのページは
同じrendererでの単独生成と本文を一致させる。Rubyは`<ruby>`・`<rt>`で出力し、タイトル直後にNEPL3d正本への相対リンクを置く。成功した生成物の差分をレビューしてからprojectionへ反映する。
各Markdownのヘッダーは、そのページの正本・alias・出力設定と、利用するリンクのroute・fragmentに依存する。集合全体のidentity、schemaに依存するdocument digest、ページごとの参照依存一覧は生成manifestに記録する。無関係なページや内部schemaの変更で本文・参照が同じ場合、対象Markdownのbyte列を保持する。
`cargo run --locked -p nepl3-tools -- doc-canonical html dist/doc-canonical` は、同じ正本からHTML一式を新規出力します。
HTML集合の有限出力予算を明示する場合は、registryの `html_output_limits` に8資源をすべて指定します。
Markdown用の `output_limits` とは別の設定であり、未指定時は従来のHTML既定値を維持します。
停止した実行を成功として再試行せず、新しい設定での生成は別の実行として記録します。
いずれも文書の明示的な生成工程とし、Cargo build.rsへ入れません。

Doc HTMLの配置は、固定版Playwrightと対応するChromium・Firefox・WebKitでCI実行します。
実NEPL3入力からproduction backendで生成した13例を、2画面幅・3文字サイズ・3行高で表示し、
Ruby/Annoのbaseline、複数行、入れ子、注釈と前後行の高さ予約を検査します。
文書のJavaScriptは無効です。これは静的HTMLの検査であり、Wasm実行や支援技術の操作試験ではありません。
runner不在・例の欠落・配置不一致は失敗となり、quality jobも失敗します。

```sh
python -m pip install -r tools/audit/doc_html/requirements.txt
python -m playwright install chromium firefox webkit
mkdir -p dist/doc-browser
cargo test --locked -p nepl3-tools --test doc html::browser_layout_corpus_from_real_doc_source -- --exact --nocapture > dist/doc-browser/corpus.log
python tools/audit/doc_html/browser.py --corpus dist/doc-browser/corpus.log --css crates/languages/doc/html/assets/doc.css --output dist/doc-browser/results.json
cargo build --locked -p nepl3-tools
python tools/audit/doc_html/export.py target/debug/nepl3-tools dist/doc-browser/export-modes
```

Linuxではbrowser用のsystem libraryも必要なため、CIは`playwright install --with-deps`を使います。
ブラウザjobは全体を60分で制限し、Python依存の導入は5分、OS依存と対応する3ブラウザの導入は30分の別stepで制限する。準備が遅い場合にも後続の2経路のsite build・実ブラウザ検証・payload固定を実行する余地を残すための時間配分であり、downloadの成功や完了時刻を保証するものではない。導入の失敗・取消・期限超過を成功扱いにせず、qualityはdoc-browserのsuccessを必須とする。検証を省略して成功にしない。各段階の開始・終了・結果はActionsのstep記録とlogで確認する。
CIではrunner imageが既に設定している3個のUbuntu archive mirror候補のpriorityだけを変更し、HTTPSの公式primary archiveをAzure mirrorより優先する。既知のmirror listとの完全一致を検査し、未知の内容・symlink・非通常fileは変更せず失敗させる。候補URI、suite、component、署名鍵、APTの検証設定は追加・削除・変更しない。これは取得経路の優先順位であり、通信速度の保証ではない。根拠は[runner imageの設定](https://github.com/actions/runner-images/blob/ubuntu24/20261012.334/images/ubuntu/scripts/build/configure-apt-sources.sh)と[Ubuntuのarchive検証方式](https://documentation.ubuntu.com/security/software-integrity/archive-verification/)を参照する。
PowerShellで実行ログを保存する際は、[ローカル環境](#ローカル環境)のUTF-8の指針に従ってください。

## ページ集合と移行候補

内部のページ参照を含むDoc原稿は、[21章](spec/21-doc-pages.md) の登録manifestから
一括生成できます。全ページの参照・表示anchor・出力pathを検査してから保存します。

```sh
python tools/migration/contract.py
python -m unittest discover -s tools/migration -p test_contract.py
mkdir -p dist
cargo run --locked -p nepl3-tools -- doc-html pages doc/migration/pages.json dist/doc-migration
```

[最初の移行候補](migration/README.md) は実際のDoc処理系でHTMLへ変換します。
CIは限定変換器の固定した移行前fixtureとの一致と生成をLinuxで検査し、
Ubuntuの生成物をartifactへ保存します。現在の仕様からの生成・差分検査は
別の `doc-canonical` 経路で行います。
これは公開deployでも正本切替でもありません。旧anchor・Markdown projection・意味審査の
条件を満たしてから、ページ単位で正式文書を移行します。

## CIと配布

Doc単独の生成物は次で確認できます。出力先は存在しないディレクトリを指定してください。

```sh
cargo run --locked -p nepl3-tools -- doc-html export examples/document/linear-combination.nepld .tmp/linear-combination-html
```

既定の外部CSS方式では、`document.html` と `assets/` を同梱する。
HTML単体でスタイルを保持して配布する場合は、次のコマンドを使用する。

```sh
cargo run --locked -p nepl3-tools -- doc-html export --css inline examples/document/linear-combination.nepld .tmp/linear-combination-inline
```

`--css external` は既定の方式を明示する。`--css inline` は固定CSS全体をHTMLへ内包し、CSPのハッシュで許可する。manifestは方式、実際のファイル一覧、CSSのハッシュとライセンスを記録する。閲覧時はHTML単体を配布できる。複数文書でCSSを共有する場合は外部CSS方式を使用する。

Docの本文はKlee Oneの400・600をGoogle Fontsから読み込む。フォントファイルは出力へ同梱しない。ネットワークを使用できない場合は、システムの代替フォントで表示する。外部CSS・HTML内包の両方式で、CSPはfonts.googleapis.comのスタイルシートとfonts.gstatic.comのフォントだけを追加許可する。閲覧時にこれらの配信元への要求が発生する。

ブラウザー検証は、375px・1280pxでの外部CSS・内包CSS・複製HTMLの表示比較、オフラインの代替フォント、Google Fontsの実際の読み込みを含む。画像は`dist/doc-browser/export-modes/`へ出力する。サイト全体の検証ではGoogle Fontsの応答を空のCSSへ置換し、代替フォントによる表示を検査する。


数式・外部ページ・画像等の解決はまだこのlocal入口の対象外で、必要な場合は生成を拒否します。正式文書の正本切替とPages公開は、リンク・意味同等性・配布検査を含む別の工程です。契約は [20章](spec/20-doc-html.md) を参照してください。

[CI workflow](../.github/workflows/ci.yml) はmainへのpush・pull request・手動実行で起動します。feature branchのpushとPR更新による全workflowの二重実行を避け、PRではGitHubのmerge refを検査します。PR未作成のcheckpointは自動CI検証済みとは扱わず、必要なら手動実行します。Rustのworkspace testとClippyはLinux・Windows・macOSで実行し、fmt・rustdoc・allocation regression・外部consumer全体・Doc移行とcanonical生成はLinuxで一度実行します。repository checkはrepository-contract jobへ集約します。

tag pushの自動CIも維持します。CI成功だけで正式releaseや公開確認済みとは扱いません。

siteの全Python試験はLinuxのsite-publication jobで実行します。Windowsではjunction拒否、Windows/macOSではstdinへ渡す引数の構築と実processの強制終了・HTTP通信と期限、macOSではsymlink祖先を持つtemporary rootの回帰だけを追加実行します。stdinの試験はprocess呼出しをmockして渡す値を検査し、実際のprocess間転送の証拠とは区別します。共通のmanifest/hash/tar検査をOSごとに反復しません。evidence runnerのファイル・process境界は3 OSで維持します。

文書だけの変更も対象です。固定名 `quality` は引き続き全jobの成功を要求し、失敗・cancel・skipを成功へ読み替えません。ブラウザ・Pulley・RP2040の実行頻度変更は、この重複削減とは別に、変更の影響範囲とmainでの拡張試験を対応させて設計します。

検査対象sourceはCI runのcommit SHAで特定します。通常のmain pushではsource tarを別artifactとして再保存せず、Git checkoutまたはGitHubのcommit指定source archiveを使用します。正式releaseで同一の配布byte列を保全する必要がある場合は、そのreleaseの成果物として扱います。

source archiveには `.git/` は含まれません。`nepl3-tools check` の履歴・Git管理対象検査にはcloneしたcheckoutが必要です。CI runのcommit SHAを使って `git checkout <commit>` し、上記の検査を実行してください。GitHubの再生成archiveは同じcommitのファイル内容を参照する手段であり、圧縮byte列の永続的同一性を保証するものではありません。

Actionsの権限は読み取りに限定し、checkoutにcredentialを残しません。外部actionはcommit SHAで固定し、DependabotがCargo依存とActionsの更新PRを作成します。依存更新時も仕様と検査を確認します。

GitHub側ではdescription・topics・文書へのhomepageを設定し、Issuesを有効、Wiki・Projectsを無効にします。merge後のbranch削除、依存の脆弱性通知・修正PR、secret scanning・push protection、非公開の脆弱性報告を使用します。mainの保護には必須check `quality` を用い、設定後は実際のrepository状態を確認します。

開発はbranchとPRで進め、mainへ統合する前に独立レビューとCIを確認します。mainの保護設定は `quality` 必須・最新mainに対する検査必須（strict）、管理者にも適用、force push・削除は禁止とします。GitHubアカウントによる必須承認数は設定せず、agentの独立レビュー記録と区別します。

共通基盤のWASI試験、ブラウザWasm向けbuild、ARMv6-M向けbuildとRP2040 emulator実行は、上記のPortable execution CIで検査します。これらの実行範囲と、WASI CLI・LSP・operation provider・Web Playgroundという製品入口の完成は区別します。各入口には実装した操作を実runnerで通す受入試験を追加し、foundationの試験やnative開発toolsの成功だけから製品全体のcross-target対応を推定しません。ブラウザ向けbuildも実ブラウザでの実行とは別の証拠です。runtime releaseは該当するconformanceの実行証拠がそろってから設けます。

Web/TEA/siteとDoc移行の計画は [14章](spec/14-web-ui.md)〜[16章](spec/16-doc-migration.md) に従います。現在のCIは実装と生成物を検査し、Pages公開はT20の公開前条件を満たしてから行い、公開後の試験を別に記録します。T21は初回公開とは別に最終完了へ必須で、移行前はMarkdownを正本とします。

Pagesの実装では、公開後smokeが失敗したcandidateに対して [15章の復旧契約](spec/15-site.md) を実行します。public smoke済みLKGの元tarを通常のActions retentionとは別に保持し、同じpublisher lockで対象identityを確認して1回だけ復旧・再smokeします。新しい健康な公開や対象不明時は上書きせず停止します。復旧できても元candidate/runはfailedです。現在はこの設計の整備であり、live Pagesの保存先・journal・復旧workflowは未実装です。

workflowの構文・権限・依存jobの扱いは [GitHub Actions公式仕様](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax)、artifactの保存は [公式ガイド](https://docs.github.com/en/actions/tutorials/store-and-share-data) に従います。

## branchとPRの統合手順

通常は更新済みmainから短命のtopic branchを作り、一つの論理的変更と関連試験を同じPRで閉じます。同じ要求の修正を別の依存PRへ分散させず、無関係なtopicを取り込む統合branchへ転用しません。実装中の主要topic一つとレビュー・CI待ち一つ程度を目安とし、同じ領域の未統合stackを伸ばす前に先行変更を閉じます。独立した作業を禁止する件数上限ではありません。

mainの取得・確認だけでは作業branchを更新しません。必要なAPIや修正の導入、競合解消、strict gateへの対応など、理由がある時点で更新し、その理由をPRへ記録します。統合順序を決め、レビュー修正と必要なbase更新をまとめてから統合候補を固定し、必須CIを完了させます。同じtreeでも、別headの成功や別baseとの検証を現在候補の成功へ読み替えません。保護設定を緩めて同期を省略しません。

依存PRでは親PRと親head、子固有のcommit範囲を記録します。親の統合後は旧base・旧headと子branchからの参照を確認・保全し、子固有の差分だけを新mainへrebase/cherry-pickして整理します。親がsquash済みなら、古い親commitを子の変更として再投入しません。元系列とのrange-diff、最終差分、競合解消を確認し、必要な再レビューと新候補のCIを行います。共有branchの書換えは利用者・子branchへの影響を確認し、remoteの期待SHAを指定したforce-with-leaseを使います。通常のforce pushは使いません。確認できなければ新branchへ固有差分を移し、旧branchを保全します。

通常の単一変更PRはsquash mergeを既定とします。例外の理由を示したうえで、個別変更を線形に残す場合はrebase merge、元のcommitと統合点を保持する場合はmerge commitを選びます。rebase mergeは元のSHAを保持しません。統合後のtopic branchを別の作業へ再利用せず、公開済みmainは別途合意した履歴移行なしに書き換えません。既存stackも一括で無条件に書き換えず、親から順に整理します。

PRには対象commit・base、確認した契約と差分、重要な指摘と解消、独立実行とログ確認の区別、未確認範囲を短く残します。merge queueは導入済みとは扱いません。必要になった場合に既存GitHub機能と`merge_group`のCI対応を別途検証します。独自の統合管理frameworkは追加しません。

この運用は [Gitのtopic workflow](https://git-scm.com/docs/gitworkflows) と [GitHubの統合方式・squash後のbranchに関する注意](https://docs.github.com/en/pull-requests/reference/pull-request-merges) を参考に、NEPL3の独立レビュー・strict CI条件へ適用したものです。

## 実装と独立レビュー

失敗した試験を通すために要求を縮小したり、必須target・検査を除外したり、資源制限やbranch保護を緩和したりする変更は、通常の実装修正と区別します。元の要求、変更理由、失われる保証と代替検証を具体化し、既にユーザーが承認した範囲かを確認します。未承認の要件縮小・権限や公開設定の変更は、その内容を示して承認を得るまで適用しません。要求を保存する仕様誤記・型定義の整合や通常の実装修正まで、一律の承認待ちにはしません。

独立レビューでは、契約違反・安全性・誤結果・必須検証不足を現在の変更で解消します。密接に関連する保守性の改善は範囲を確認して取り込み、独立機能・広範囲な再設計・任意の追加検査は別の要求として採否を判断します。同じ原因の再指摘が続く場合は、変更を足す前に契約と期待値を再確認します。待機中に進める作業はレビュー対象を変更せず、未確定の契約に依存しない範囲とします。レビュー担当には固定commitと確認範囲を渡し、試験の出力先を分けます。共有refsの更新は統括するメインagentが行います。

Doc関連の共通値・wire・文書意味APIを固定する前に、[早期inventoryとgap audit](doc-inventory.md) を確認します。`cargo run --locked -p nepl3-tools -- doc-inventory --check` は固定commitの原本と照合し、現在の文書・契約の追加/変更/削除を報告します。通常の `check` とは分離し、baselineの履歴を取得した上で明示的に実行します。現在の網羅性を主張する場合は新しいcommitを監査して `doc-inventory --check-current` を通します。現時点のbaselineと作業treeには差分があり、strict検査が失敗することを未移行/未監査の成功へ読み替えません。再生成方法と履歴要件は監査文書を参照してください。

メインagentが設計具体化、実装、試験、指摘修正と統括を担当し、subagentには独立レビューだけを依頼します。レビュー担当はメインagentの説明だけを根拠にせず、元の契約、実コード、失敗系、期待値の根拠、差分と実行結果を確認します。メインagentが必要な修正・再レビュー・再検査を確認して統合します。専用branchでこまめにcommit・pushし、未レビューのcheckpointと統合可能な変更を区別します。利用上限等で独立レビューが未実行の場合も成功にせず、独立して進められる作業を続けます。具体的な規範は [AGENTS.md](../AGENTS.md) を参照してください。

HTML fragmentの生成adapterは `python tools/generate/markup.py`、schema projectionは `cargo run --locked -p nepl3-tools -- markup --write` を使用する。fragment単体の成功をDoc/asset/KaTeX/Web全体の受入へ拡張しない。

Doc HTMLの値schemaは `cargo run --locked -p nepl3-tools -- doc-html --write`、型付きadapterは `python tools/generate/doc_html.py --write` で生成し、通常checkで照合する。`cargo test --locked -p nepl3-doc-html` とtoolsのDoc試験でnative/実source経路を検査する。local-onlyのfragment成功を、資源解決・配布文書・T23全体の成功へ拡張しない。
# 正本と観測記録の境界

意味の規範は `doc/spec/`、構文・依存・値と操作の機械契約は
`design/forms.json`、`design/dependencies.json`、`interfaces/` が所有する。
これらは優先順位で矛盾を隠すための階層ではなく、異なる責務の正本である。
同じ契約が食い違ったときは仕様・schema・生成物・試験を一緒に訂正する。

`design/tasks.json` は計画、`design/acceptance.json` は受入定義、
`implementation-status.json` は観測状態と証拠参照を所有する。`design/review.json`
は課題台帳であり、correctedはruntime合格を意味しない。`tasks/*.md` は生成表示。
Docページの正本とMarkdown projectionは `doc/canonical.json` の対応に従う。
生成adapterはgeneratorの入力から再生成し、JSONという拡張子だけで全てを正本としない。

`doc/migration/generated/doc-inventory.json` は固定された過去commitの派生監査であり、現在の全文書
一覧ではない。保存によりbaseline改変を差分と再生成検査で検出するため管理を維持する。
script inventoryは必要時に生成する派生監査資料であり、仕様の新しい正本として保存しない。

`design/review.json` のopen課題は対象taskの完了制約として使用し、correctedの説明は
歴史記録として読む。現行制約を解決せず、台帳の移動や削除だけで完了可能にしない。
rootの `languages/` は文法定義、`crates/languages/` はRustの意味処理実装である。
`site/` は公開入力と静的asset、`tools/site/` はhost側の配布処理と試験を所有する。

Grammarのproduction compilerによるbootstrap一致検査は恒久的な回帰検査である。
一方、初回入力用seed adapterは置換可能なhost補助であり、現在はDoc生成も使用する。
代替する検査済みpackage読込経路が成立するまで、移行用という名称だけで削除しない。
Doc移行候補の作成toolは全対象ページの切替・参照更新後に役割を再評価する。

taskの段階着手には利用する前段成果物が必要。`depends_on` の全タスク完了は
当該taskをcompleteにする条件である。部分的な実装・監査をin-progressで記録しても、
依存先や全受入が完成したことにはならない。過去の段階証拠への参照は索引として扱い、
現HEADの実行証拠や正式な受入認定へ読み替えない。

証拠の保存は [共通収集手順](../tools/evidence/README.md) に従う。
実行test、レビュー文章、公開記録は異なる証拠種別である。保存場所の名前に関わらず、
review成功からconformance合格、uploadから公開済み、公開済みからLKGを推定しない。
新しい保存script・sourceコピーを結果配下に作らず、再現に必要なcommit/path、宣言入力、
command、環境、原出力とhashを使用する。

## Portable execution CI

WASI foundationは同じcomponentをWasmtime 44.0.1のnative codegenと
Pulley64で実行し、終了状態・試験数・elapsed以外の出力を比較します。
PulleyもCraneliftでbytecodeを生成するため、別compilerの検証とは扱いません。
空のlibrary test binaryはemptyとして記録し、集約では実試験の成功を要求します。
各processは180秒で停止・回収し、失敗ログもartifactへ保存します。
比較用componentは `cargo test --release` で最適化します。通常のdebug WASI試験は
別途維持します。非最適化のengine parse全20件はCIのPulleyで180秒を超えたため、
試験の削除やcoreの資源上限変更ではなく、配布時にも使う最適化コードを比較します。

[RP2040 adapter](../conformance/targets/rp2040/README.md) は別workspaceの
bare-metal harnessです。production core/reader/wire/engineの依存を使用し、
HAL・UART・allocatorを外側へ置きます。ARMv6-M buildと固定版rp2040jsでの
UF2実行は別job・別証拠です。初期実行範囲はsource位置・budget・NDFの4件で、
Reader/Engine全受入や実機試験の代わりにはしません。

実ブラウザのWasm・Playground、RISC-V、big-endianの検査はそれぞれ独立した未達範囲です。
このCI整備をDoc HTML・文書移行・Pages公開の完成へ読み替えません。
CIの区切り後はDoc生成を進め、意味・リンク・安定IDの対応を検証できたページから
nepld正本へ移行し、検査済みの同じsite artifactを公開します。

### Inline schema-validation frontier

Structural validation retains up to eight borrowed sibling groups in a fixed
inline array. Each group pairs a value slice with one expected type or an
exactly aligned field-descriptor slice. A remainder reuses the slot freed by
its current group; unary chains retain no empty ancestors. Wider lists no
longer require storage proportional to their width, while deeply branching
inputs spill with precharged fallible capacity sized for the actual group.
The frontier retains overflow capacity for reuse.

Traversal and schema checks remain forward depth-first. Every child is still
charged individually for Work before any child Nodes/depth check, preserving
partial Work usage and ordinary error order with Allocation nonbinding.
Allocation-versus-Work stop precedence can change because the real storage
requests change; larger groups may cost more for deeply branching inputs.
Zero-allocation wide-input and exact/one-short deep-branch spill regressions
cover both sides of this tradeoff. Removed AllocationUnits represent removed
heap requests, not waived validation. Full acceptance remains separate.

## Pure saved execution-scope derivation

`ExecutionScope::child` polls the shared Budget, applies the heap-free pure
transition in `suspension/execution/admission.rs`, and records a typed depth
stop when derivation fails. Each saved child limit is the minimum of its
parent and requested limits; depth is a checked increment bounded by the
resulting depth ceiling. Child construction does not perform callback/resource
admission. `ExecutionScope::run` retains that responsibility across Await.

```sh
CARGO_NET_OFFLINE=true cargo kani -p nepl3-suite --harness suspension::execution::verification::
```

The derivation harness checks arbitrary saved/requested u64 fields against a
u128 depth reference and explicit field minima, including two-step ancestor
composition. A separate harness calls the actual public child method with
arbitrary observed Usage and all prior stop reasons, checking unchanged
accounting and first-stop precedence. That wrapper harness uses unlimited
current Budget ceilings and active depth zero; it does not prove arbitrary
current Budget ceilings, active depth or private measurement state. Native
boundary tests additionally cover active host depth four, overflow, exact and
one-short depth ceilings. Existing scheduler/root integration tests remain
required. Neither harness establishes scheduler correctness, authorization,
callback execution, whole-runtime purity or physical memory bounds. T11/T12
and the existing acceptance entries are not completed by this change.

## Pure resource-transition verification

`Budget::charge` applies the pure scalar transition in `budget/charge.rs`.
The transition receives the prior counter, limit, amount and first stop and
returns a typed charged/stopped outcome. Its mutable application boundary
updates only the selected counter and stop. This is a bounded implementation
scope, not a claim that every Budget operation or core API is pure.

The Kani harness in `budget/verification.rs` calls that same production method.
It admits all u64 fields, all seven resources and all nine current stop reasons,
including overflow, zero charge, a counter above a lowered ceiling and an
existing stop. A u128 specification checks the result and complete Usage;
limits, active depth and observed depth must remain unchanged. The harness has
no loops, recursion, input assumptions or alternate verification implementation.
Its enum generators must be updated when resource or stop variants are added.

`Budget::observe_depth` likewise applies the pure transition in `budget/depth.rs`.
Its production harness admits arbitrary active depth, relative depth, ceiling,
prior stop, historical Usage depth and current measurement depth. It checks the
u128 absolute-depth sum, first-stop precedence, both independent high-water
marks and every unrelated field. Old marks above a lowered ceiling are retained;
only the newly observed absolute depth is checked here. This individual harness does not prove
`measure_depth`, `with_depth`, `with_ceiling` or callback restoration.

Use Kani 0.68.0 (CBMC 6.11.0, bundled nightly-2026-08-21) separately from the
normal Rust 1.97 toolchain. Kani is a development tool and introduces no
production dependency. Install it following its official installation guide:

```sh
cargo install --locked kani-verifier --version 0.68.0
cargo kani setup
cargo fetch --locked
CARGO_NET_OFFLINE=true cargo kani -p nepl3-core --harness budget::verification::
```

Kani 0.68.0 does not accept `--locked`. Preserve and compare Cargo.lock before
and after verification; a missing offline dependency is an execution failure,
not a passed proof. Keep the exact source revision, lock hash, tool versions,
command and raw output with the run evidence. Normal tests, Clippy and target
builds remain separate checks. The harnesses cover the individual transitions
and callback boundaries described here. They do not prove other Budget
operations, schema traversal, physical memory bounds or the compiler/verifier's
own correctness.

`Budget::record_observed_usage` applies `budget/observed.rs` as a pure transition
of Usage, measurement depth and sticky stop. Its production Kani harness checks
all eight fields together using u128 reference sums: admission is atomic,
field-error precedence is preserved, and admitted already-completed work is
recorded even after an existing stop. Failed admission retains Usage and the
measurement mark; limits and active depth are unchanged. This proof does not
authenticate host observations or establish the saved grant that authorizes them.

`Budget::with_depth` and `with_depth_at_least` share the pure entry transition
in `budget/depth/entry.rs`. Two production-method harnesses check admission,
first-stop precedence, independent high-water marks and callback suppression on
rejection. A symbolic callback checks entry state and supplies an arbitrary
terminating post-state and Result. The wrappers restore only saved active depth
and preserve all other post-callback fields and the callback Result, even when
that Result differs from the sticky stop. These proofs concern this boundary,
not callback computations, generic error conversions, panic/unwind restoration,
divergence or authorization to replace/reset a Budget. They do not establish
Usage monotonicity across an arbitrary whole-Budget replacement.

The required `resource-charge-proof` CI job runs the pinned verifier and keeps
its raw output and source/lock identity for 14 days. The quality gate requires
this job to succeed; the artifact is scoped proof evidence, not full acceptance.

`Budget::with_ceiling` uses the pure admission function `budget/ceiling.rs`.
The eight effective limits are component-wise minima. Admission checks cumulative
usage in source/work/nodes/allocation/output/diagnostics/events order, then checks
historical usage depth last; active and measurement depth are not admission inputs.
The production-method Kani harness uses arbitrary fields and prior stops, checks
callback suppression on rejection and entry state on admission, and models an
arbitrary replacement Budget with an independent callback Result. Every returning
path restores only the saved outer limits; other callback state and its Result
are retained. Nested ceiling intersection cannot widen limits, but a callback
that directly replaces its Budget is not constrained by that guarantee. Panic,
unwind, divergence, generic error conversion and whole-runtime acceptance remain
outside this proof.

`Budget::measure_depth` completes its local observation through the pure
`budget/depth/measurement.rs` function. Entry rejects a prior stop before the
callback; otherwise the local mark starts at the caller's active depth. Every
returning callback path merges the local mark into the saved enclosing mark
before resolving the Result. A callback error takes precedence over a different
sticky stop. A successful callback is followed by a stop check and returns the
nonnegative difference from the saved base only when still running.
The production-method Kani harness checks these rules, entry state, callback
count and unchanged post-callback fields using arbitrary symbolic states. Its
signed wider-integer difference is independent of production saturating_sub.
The arbitrary post-state model probes the wrapper boundary and does not authorize
Budget replacement: the public contract remains limited to pure validation
callbacks that never replace the Budget. Ordinary nested tests also check a
semantic validation error concurrent with resource exhaustion. This does not
prove validation internals, generic error conversions, panic/unwind, divergence,
or formal acceptance.

Shape admission callers must also preserve depth overflow before calling Budget.
The Math, Doc and Sentence graph validators use checked addition for caller base
plus the live traversal stack and cached subtree height. Saturating these sums
would hide an overflowing depth when the configured limit itself is u64::MAX.
Their `--test shape absolute_depth_overflow` regressions cover one-node shapes
and shared DAGs at exact-fit and overflowing bases, restored active depth,
retained charges and a sticky DepthLimit. The DAG fixtures visit the shared child
first on a shorter path, so the longest-path check cannot be replaced by the
maximum live stack. This is a caller-side regression scope, not a proof of every
rendering, lowering, evaluation or host depth calculation.

The same overflow gate applies when a previously checked handle is reused at a
higher caller depth: Math binding analysis and evaluation, Sentence plain-text
rendering, foreign occurrence enumeration and foreign closure validation reject
an overflowing absolute depth with sticky DepthLimit. These callers retain their
existing charge order and restore the enclosing active depth through Budget.
Regressions create each handle at base zero using the same Budget before testing
the higher base. One-node exact-fit controls cover binding, evaluation, text and
shape-only foreign enumeration; the foreign validation regression instead checks
that overflow is rejected before an intentionally invalid guest is validated.
These examples do not prove guest execution or all host-side depth calculations.


A host-side Reader composition regression in `nepl3-provider --test reader`
carries the saved terminal Read proof through Connection::send, fragmented
Connection::receive_pending_reply, source admission, typed Report comparison and
ReaderSession::resume. A source-policy failure closes the transport and preserves
the Reader slot; subsequent send/receive attempts perform no I/O. A truncated
Reader frame also preserves the slot. A later domain Report mismatch leaves the
slot pending but does not retroactively close the successfully admitted transport.
The successful path preserves the Unicode diagnostic/mapping and consumes exactly
one frame before a following Close. Only resume consumes the Reader slot.
The Reader dependency is test-only. This is same-process I/O composition using a
shared cumulative Budget, not a remote Reader implementation or authenticated
cross-process usage accounting.

### Source admission interruption coverage

`cargo test --locked -p nepl3-core --lib source::tests::` exercises actual
`SourceAdmission::admit_existing` calls using fixed valid UTF-8 snapshots. It
sweeps each SourceBytes, Work and AllocationUnits ceiling from zero through an
ample-budget baseline call's usage, checks all nine prior stop reasons, and
preserves the first stop on a direct retry. The two-entry seed covers a fresh middle key,
independently stored duplicates, shared-storage duplicates, digest conflicts
and locator conflicts. Assertions check the admission order, sorted index,
shared-storage membership/order, retained earlier entries and unchanged
counters unrelated to admission. A late allocation-stop witness checks that an
already charged SourceBytes amount is retained without publishing a partial ledger.
The empty-ledger case has its own baseline-derived ceiling sweep. Fixture
hashes and locators are checked independently by a normal test.

This is native boundary-test evidence, not formal verification. Experimental
Kani 0.68.0 checks of both the two-entry ledger and the reduced first-admission
case reported out-of-memory failures; neither established a proof. Their
experimental checkpoint is kept separately and no unverified harness is added to the CI
proof gate. The tests do not establish arbitrary ledger/text bounds, exact
Work/Allocation costs, physical allocation failure handling, remote usage
authentication or complete runtime acceptance. The existing scoped resource
proofs and the outstanding acceptance states are unchanged.

### Saved execution-scope re-entry coverage

The suite's `suspension::execution::tests::` native regressions cover the actual
`ExecutionScope::root` and `run` composition. A saved frame whose Work ceiling
has already been exceeded is rejected before observing its saved depth: the
callback is suppressed and the full Usage value is unchanged. This distinguishes
the required ceiling-before-depth wrapper order from the reversed order, even
though each Budget wrapper has separate scoped proofs. A later zero-depth ceiling
also rejects a saved frame without callback execution or a new depth observation.
Further cases retain a temporary capture ceiling after the outer ceiling is
restored, and preserve a typed callback error and charged work while restoring
outer limits and a nonzero active host depth. Root construction intentionally
defers cumulative resource admission until `run`.

These are native composition regressions, not additional formal proofs or a
claim that a production defect was found. They do not establish scheduler or
remote-host correctness, panic/unwind restoration, or complete runtime acceptance.

### Markdown batch validation reuse

The annotated Math preparation loop validates its immutable containing Doc once
when it encounters the first Math node. Crate-private host helpers reuse that
native `ValidatedDocumentSyntax` only inside the same registry, source-admission
ledger, cumulative Budget and active-depth scope. Each selected Math guest still
passes the existing schema/foreign-closure validation, lowering, shape checking,
MathML and structural TeX preparation. Public single-node entry points continue
validating arbitrary input. This is not a portable or cross-operation paid-work
proof. Full Doc validation still includes unselected nodes and embeds.
The loop rejects changed limits or active depth before reuse and after every
guest preparation, including the last guest. This guard does not detect an
arbitrary custom codec replacing the Budget with another value having identical
bounds; preserving cumulative usage remains the codec's contract.

The SVG page profile prepares plain text lazily at the first image requirement
and reuses it for that page's later images. Image-free pages retain complete
PageSet admission without redundant alt-text preparation. Static SVG validation,
asset resolution and rejection of unused assets remain in place. All phases use
the original cumulative Budget; stops are not reset and limits are not raised.
Math preparation now precedes lazy image preparation, so competing failures can
be reported in a different order; byte-identical error strings are not promised.

Regression coverage compares multiple Math fragments with the independently
validating public path and requires lower Work and AllocationUnits. Image-free
pages must match the plain page profile's complete Usage and output. Multi-Math
page cases retain exact/one-below limits, cancellation, elevated caller depth,
invalid origin/unreachable node/unused embed rejection, and faithful output.
These native checks do not complete formal acceptance or prove all rendering
paths linear-time.

### Checked PageSet preparation reuse

PageSet resolution hashes the enclosing PageSet and document values together.
Guest identities now use versioned Foundation components and operation-domain
wrapping; group NDF reuse across that encoding boundary remains unfinished. It keeps all native closure,
source, environment and outer schema checks, and preserves independently
separated digest domains. Standalone preparation still encodes/checks its input.
Guest hash work now precedes label discovery, so competing failure order may
change. Tests compare mixed empty/single/multiple guest pages with independent
standalone component identities and exact/one-short resource ceilings.

The same operation retains immutable native document structures in CheckedPages.
Selected Markdown Math preparation borrows these structures instead of repeating
containing-Doc validation; guest selection, semantic checks, lowering and output
preparation remain. The native unresolved-text entry shares the ordinary text
traversal, but accepts no external resolutions and therefore needs no identity
hashes for their verification. Encountered inline guests remain unresolved.
This supplies image alt text without re-encoding and re-hashing its full owner.

Both native entries check limits and active depth, preserve stopped budgets, and
require continuation of the same cumulative Budget/registry/source admission.
Matching bounds do not prove paid-usage identity. These are in-operation native
proofs, not wire receipts, cache authorization, guest semantic proofs or complete
runtime acceptance. No resource ceiling is raised or reset.

### Digest request lookup probes

A batch node visit finds the first matching immutable-reference request with one
charged lower-bound search, then scans equal requests in their existing order.
Every run candidate and one terminal probe are charged, including end-of-index;
completed requests consume the probe but do not restart hashes. This replaces a
second binary search without tying Usage to address rank. The domain, encoding,
active hash scopes, insertion shifts and request-order results are unchanged.
Direct regressions cover missing addresses and duplicate runs at different ranks,
all short Work ceilings, sticky stops and completed matches. No universal CPU
speedup is claimed for duplicate-heavy inputs; the deterministic Work change and
actual encoding/hash outputs are separate measurements.

### PageSet guest digest の mapping scope 回帰確認（2026-10-10）

`nepl3-doc-core` の `foreign` integration test に、外部 codec・親 DocumentSyntax・ForeignClosure 自身の mapping を分けた native fixture を追加した。外部 mapping の変更は closure bytes・document digest・PageSet identity を変えず、親文書の mapping の変更は guest identity を保持する。closure 自身の mapping の変更は guest・document・PageSet identity を変える。guest digest は各成分domain・Entry framing・operation domainと独立した wire encoding の連結から照合し、PageSet 内の group 値・standalone preparation・fresh codec での portable reconstruction とも比較する。

closure-owned source endpoint を欠かした場合は、同じ endpoint が文書と外部 store にあっても standalone/batch とも拒否する。これは native FoundationCodec の所有境界を確認する回帰試験であり、任意の custom codec の文脈非依存性や全受入群の完了を主張しない。guest view に必須の mapping 自体を除去する別ケースは、この追加試験の範囲外である。

### source position の独立期待値（2026-10-10）

`nepl3-core` の `contracts` integration test は、BOM・日本語・補助Unicode scalar・CRLF・単独CR/LFを含む固定入力について、UTF-8/16/32の期待位置を明示する。変換に成功した位置だけの往復確認から、全ての表現可能な位置を両方向で要求する確認へ変更した。scalar内部・CRLF内部・範囲外のoffsetとpositionも区別して拒否を確認する。BOM直後の正しいbyte offset 3を誤って拒否する一時的なmutationは、この試験を失敗させた。production sourceを復元した後、contractsの35試験が成功した。

これはT01/E01に関係する固定oracleの補強であり、実ブラウザーでのfoundation Wasm実行や七target分の正式受入証拠を追加したものではない。E01を含む受入状態は変更しない。

### Browser foundation source-position slice（2026-10-10）

`conformance/targets/browser` は production の `SourceSnapshot` / `LineIndex` を呼ぶ test-only cdylib を Wasm 化する。固定した173ケースを Chromium・Firefox・WebKit の全てで照合する runner を `tools/emulators/browser` に追加した。期待値は変換器から生成せず、BOM・日本語・補助scalar・改行・空入力・末尾CRLF・snapshot mismatchのbyte/column表から固定する。fixtureの正確なUTF-8 bytesもWasmから読み出し、同じbyte幅の文字への置換を検出する。

runnerはclean checkoutに結び付いたbuild、u64/BigIntの型付き結果、各engineのraw observations、version、input/binary hashesを保存する。Linuxのdescendant trackingはdetached browserとreparentingを扱い、timeout時にTERM/KILLと終了確認を行う。trusted test runnerの範囲であり、敵対的processの隔離や暗号学的実行証明ではない。十個のPython失敗系試験とadapterのhost試験・clippy・Wasm build、basedpyright all-modeがlocalで成功した。三engineの実行結果は対応するCI artifactで別途確認する。

これはE01全七targetのAcceptanceEvidenceを組み立てる処理ではない。`design/acceptance.json`、LKG、publication identityの状態は変更しない。

### Native / WASI source-position oracle（2026-10-10）

`tools/tests/source/position.rs` はbrowser sliceと同じ173ケースのJSONを`include_str!`で読み、privateな型付きschemaで検証してからproductionの`SourceSnapshot` / `LineIndex`を直接呼ぶ。empty input・末尾CRLF・三種類のsnapshot mismatch・canonical u64・invalid positionを含む固定inventoryを全件実行する。余分なfield、重複field、未知のcase/selector/error、欠損fixture、不正な引数を拒否し、期待座標やerrorを変更した場合は実行照合が失敗する。nativeの三OSとWASIは同じ入力を使い、別の期待値生成器を追加しない。

CIは既存の`tools/evidence/runner.py`で各native targetとWasmtimeのfocused command・tool versions・host identity・raw logsを保存する。三つのintegration testsはlocal Linuxとchecksumを確認したWasmtime 44.0.1で成功し、focused Clippyも成功した。Windows・macOSの実行成功はそれぞれのCIログを確認するまで主張しない。これらはbounded sliceのcommand evidenceであり、E01七targetの正式受入やT01完了への自動昇格は行わない。

Wasmtimeのdownload/extractionはCI runnerのtemporary directoryで行う。source checkoutへ未追跡の配布物を置くと、既存evidence runnerのclean-source gateが証拠採取前に拒否するためである。checksum検証とclean-source gateは維持する。

### 通常Doc HTML内の数式

`sentence cons math Math frac 1 2 nil` は文中の数式、`display Math frac 1 2` は別行のBlockを表す。
通常のexport/pagesはこれらをMathMLとして表示できる。SVG化や生成後のHTML手修正は不要である。

```sh
cargo run --locked -p nepl3-tools -- doc-html export --css inline --math-renderer mathml-only input.nepld new-output
cargo run --locked -p nepl3-tools -- doc-html pages --math-renderer mathml-only pages.json new-pages
```

省略時は `katex-preferred`。native CLIの生成時KaTeX adapterは、Node 24以上と、`NEPL3_KATEX_NODE_MODULES` で指定した固定packageを使う。host能力や必要なmoduleを利用できない場合は、理由をmanifestの `math_diagnostics` に保持して独立MathMLへ移る。資源停止・期限超過・provider違反を能力不足によるMathML成功へ読み替えない。
MathML成功をKaTeX成功として扱わない。明示的な `mathml-only` ではこの能力不足診断を出さない。
数式中のRuby/Anno等をTeXへ忠実に写せない場合も、数式全体をMathMLに保ち注釈を落とさない。

## BudgetのscopeとRust unwinding

`Budget::with_depth`、`with_depth_at_least`、`with_ceiling`、`measure_depth`、`observe_depth_scope` は、通常のResult経路とRust unwindingでscopeを復元する。累積Usageとsticky stopは保持し、入れ子の深さ測定は内外の最大値を統合する。復元はstack上のDrop guardで行い、純粋なcharge・depth・ceiling遷移と停止理由の優先順位は維持する。`cargo test --locked -p nepl3-core --test budget unwind_scopes` は、内側で捕捉したunwind、取消・超過後のunwind、測定の内外peak、preflightのerror変換中のunwindを検査する。panic=abortやWasmでdestructorの実行を保証するものではなく、panicを成功Resultへ変換しない。

### Session-bound canonical Reader echoes

`ReaderSession::pending_continuation_value` exports every saved continuation field;
`pending_reply_value` wraps that projection as domain `ReadReply::Await`, with the
same pending call and Report. `resume_continuation_value` and `resume_reply_value`
compare the complete canonical echo before resuming the existing private session.
Received frames, sources, counters and context never replace private state or
supply authority for creating a new session. These are not general continuation
decoders or common `OperationReply::Await` adapters.

Export and comparison consume the supplied Budget while encoded Usage/Report
retain their saved values. Canonical source ordering and identical-declaration
coalescing leave native collector/rollback order intact. Source mappings remain
scoped to each saved checkpoint. Non-stopping malformed echoes preserve pending;
foreign-session/shape preflight cannot consume it even with a stopped Budget.
A shared-operation resource stop follows the existing terminal path, retaining
accepted collector artifacts. Existing generated-source reply closure is kept.

Focused checks: `cargo test --locked -p nepl3-reader --lib portable::continuation`
and `cargo test --locked -p nepl3-reader --test runtime echo::`. Native builtinName sender and Tokenizer pending-value echoes are covered in separate
sections below; cross-process continuation authority and formal runtime acceptance
remain separate work.


### Exact saved Invoke comparison before settlement

`Invoke::check_saved` compares request ID, operation identity, input, environment,
Limits and ordered source/resource tables against the host's retained Invoke.
It uses the existing budgeted TypedValue and SourceSnapshot comparisons and
charges resource IDs/digests/bytes before comparison. This comparison admits no
source bytes and grants no authority. Even equally malformed values may compare
equal; ordinary schema validation and authorization are still required.

`IssuedInvocation::issue_with_parent_validation` charges input validation and context
encoding to the actual parent before reserving the saved Invoke's unchanged grant.
The grant must fit the remaining capacity after those costs. Prior usage and sticky
stops survive validation or reservation failure; reservation itself is not consumed
remote usage. Legacy `issue` keeps its separate validation Budget. Parent-paid issuance does not authenticate remote measurements; the separate
cumulative-history local-child adapter is covered below.
The focused regression is `cargo test --locked -p nepl3-provider --test transport reply::delegation::parent::`.

`IssuedInvocation::settle_saved_request` is an optional entry that runs that check under the
actual parent's unreserved local ceiling before the existing identity checks and
one-time settlement. Successful comparison costs stay charged on mismatch or
stop. A failed request/identity check or an observation exceeding the grant records
no remote Usage;
the unresolved guard cancels its parent without replacing an earlier stop.
The new entry has a separate `SavedSettlementError`; the existing `Error` enum
is unchanged. The unchanged `settle` entry remains available for an independently verified
observation after a parent stop. The new entry cannot perform fresh comparison
on an already stopped parent, and does not silently bypass that verification.

Exact content equality does not connect that content to a trusted measurement
channel or distinguish repeated identical requests, reconnections or attempts.
The host must establish those associations and terminal cleanup independently.
The context digest retains its existing cycle-detection semantics; no wire
record, remote inherited Budget transport, task status or formal acceptance
result changes in this slice.

### Trusted terminal local children

`IssuedBudget::execute_local_child` consumes one relative grant in a separate local
admission context. It imports the actual parent's cumulative Usage, adds each
additive grant with checked arithmetic, and keeps depth as an absolute ceiling.
Imported historical depth must fit that ceiling even if this callback is shallow.
The callback starts at the greater of the admitted saved depth and the parent's
active depth; its caller must retain every applicable ancestor ceiling.

`Budget::observe_depth_scope` retains callback output, the fresh relative depth
peak and the sticky stop together. Preexisting stops prevent execution. A stop
reached during execution does not erase already produced output or accounting,
but retained output is not proof of success or source admission. Nested scopes
and Rust unwinding merge fresh peaks without reobserving historical Usage.depth.
`measure_depth` preserves its existing Result error precedence and stop handling.

The child settles seven additive differences and its fresh absolute depth peak;
its cumulative usage still includes imported history. Inspect both its semantic
output and stop reason. Child stops do not choose the parent's semantic policy.
The adapter rejects observable Budget replacement, counter regression and changed
limits, but is not tamper-proof against dishonest trusted callbacks. An unwound
unsettled grant cancels its parent without inventing partial consumption.

Sources are admitted once in this child's own SourceAdmission, independently of
the parent's proof; returning a source does not authorize it in the parent.
This is a terminal trusted local adapter, not a resumable child, remote Usage
authentication or default-dispatch route. Existing dispatch that interprets
relative Invoke limits as cumulative ceilings cannot be inserted unchanged.
Run `cargo test --locked -p nepl3-core --test budget` and
`cargo test --locked -p nepl3-suite --test delegation` for focused checks.

`IssuedInvocation::execute_local_child` binds that terminal adapter to the exact
borrowed authorized Invoke and returns the saved request ID, host-selected
implementation and context alongside the local execution. It consumes the
reservation once, without revalidation or a second settlement. Both issuance
paths are supported; parent-paid validation and subsequent local work remain in
the child's actual starting history. These local bindings do not authenticate
wire reports, prove complete-Invoke equality or map Reader/session/source scope.
The immutable Invoke keeps its relative grant; do not rewrite it to cumulative
limits or insert an unchanged cumulative-ceiling dispatcher. The focused test is
`cargo test --locked -p nepl3-provider --test transport reply::delegation::child::`.


### Saved Reader call through a measured builtin child

`apps/provider/tests/reader/child.rs` composes an authentic saved `builtinName`
call with the request-bound local-child adapter and the production standalone
builtinName sender. The host retains the original session/call/continuation,
authorizes the outer Invoke and builds only that Invoke's source authority.
The shared sender narrows nested source declarations before context decoding;
preparation and execution use the supplied child Budget and SourceAdmission.
The test does not duplicate request decoding or builtin dispatch, encode its
reply, or settle the sender's cumulative Usage a second time.
The unchanged Invoke contains relative additive grants; the child has cumulative
ceilings and the saved call depth. Actual increments settle once before the
original session validates and consumes the terminal reply.

The integration checks Matched, NoMatch and nonfinal NeedMore, source authority
and conflicting-content rejection, a tight child work stop with retained output,
parent admission isolation, fresh depth versus historical peak, and valid resume
after rejected child attempts. It preserves the existing generated-source outer
Report test. This is host-composed integration coverage, not a resumable child,
remote accounting proof, or formal provider-equivalence acceptance.


### Tokenizer canonical pending-value echoes

TokenizationSession exports the complete canonical TokenizationContinuation and
pending domain TokenizationReply (Await or Reserve). Resume/reserve checks
schema headers/session, unchanged limits and monotone history before shared-budget polling,
then compares the complete value against private state before consuming pending.
The selected Reader wire schema is distinct from the language plan schema.

Inner Reader and outer Tokenizer Usage/Report retain their captured values while
serialization and comparison consume the current budget. Admitted stops use the
existing collector-preserving stop path; foreign or malformed preflight retains
pending. A Reserve echo does not supply reservation authority: an actual native
SourceReservation is still required and checked by the existing implementation.

Regression tests cover both projections, all three provider kinds, reservation,
independent native-derived field oracles, schema-valid changes, mapped scopes,
repeated/unsorted sources, ambient exclusion, wrong routes, replay, and stops.
This is not a general continuation decoder, a terminal-reply codec, or a common
OperationReply Await/Reserve envelope. Formal acceptance remains in progress.


### Standalone builtinName sender and encoding retries

`portable::read::sender::execute_name` checks the selected builtinName operation,
validates the request's declared source table against explicit host authority,
and narrows context decoding to that table before calling the existing native
provider. It reuses the request codec, dispatch validation and builtin; it does
not implement another parser. A request declaration alone grants no authority.

The returned `ExecutedName` privately owns the actual native reply, captured
execution Usage and narrowed sources. `to_operation_reply` uses a separate
encoding Budget, fresh SourceAdmission for each attempt and the shared terminal
outcome wrapper. The codec scope rebinds sources and admission while retaining
the registry; it cannot reuse execution or earlier encoding source-byte charges.
The caller's admission ledger is preserved. Failed encoding can be
retried without rerunning execution, changing its captured Report/Usage or
clearing its sticky stop. Encoding consumes its own budget. The wire result does
not authenticate remote usage, and this standalone entry does not reconcile a
saved caller's cumulative history, depth, grant or session identity.

This bounded slice excludes native pending-session convenience dispatch.
Measured-child hosts remain responsible for request binding, depth, admission
and settlement; they must not settle the sender's cumulative execution Usage a
second time. Focused checks:
`cargo test --locked -p nepl3-reader --test portable sender::`.

### Native saved builtinName on the existing operation ledger

`ReaderSession::execute_pending_name` borrows the session's private pending Read
and dispatches only the selected builtinName operation. It retains the actual
parent Budget and codec SourceAdmission, checks saved limits and monotone usage,
and prepares typed sources/context before starting its relative additive grant.
Counter equality is only consistency checking; it does not prove ledger identity.

`ReadReplyContext::saved_depth` exposes the private saved Read/Dependent depth.
It grants no execution or reply authority. Native dispatch uses the larger of
saved and currently active depth. Its absolute depth cap must also cover the
historical peak. Limits/active depth restore on return; charges and sticky stops
remain. `Limits::cumulative_ceiling` is the shared pure checked conversion used
by both this path and measured-child setup, avoiding a second grant arithmetic
implementation. It neither reserves work nor settles usage.

The pending slot is unchanged by execution. `ExecutedName::into_reply` feeds
ordinary saved-session validation/resume; invoking execution again reruns and
charges the pure builtin. Encoding retries instead reuse the immutable result
with fresh encoding admission. This same-ledger helper is not inserted into the
separately admitted measured-child route. NeedMore remains terminal for that
immutable snapshot; a larger revision starts a new read rather than reviving the
consumed continuation. Resource Stop is not converted to resumable Await.

### Identical syntax source-prefix checkpoints

Within one checked ForeignClosureGroup conversion, the wire encoder may retain
one complete SHA-256 state after the outer ForeignSyntax.bundle.sources prefix.
The operation fixes the foundation schema and domain. Reuse additionally checks
the complete guest schema, category, and ordered native snapshots, including URI
and text via metered snapshot equality. Canonical root IDs are normalized to zero.
The remainder of the bundle and its environment reference are still encoded in
order. This preserves expanded v1 identities and every local source declaration;
it is neither a compact wire format nor a generic subtree digest cache.

All native, schema, ownership and source admission checks precede this private
optimization. The checkpoint is retained only after a successful digest. Hits
reobserve its maximum absolute depth, meter comparisons and SHA-state copies,
and remain subject to sticky Budget stops. Native storage sharing can make key
comparison cheap; independently allocated equal snapshots still pay for byte
comparison. Cold/missing prefixes have additional checkpoint bookkeeping cost.
Nested source lists later in the syntax stream are not skipped.

Regression coverage compares component identities with independently emitted
canonical bytes across SHA block boundaries, checks changed prefix keys and
suffixes, and tests exact/one-short warm resource limits. This optimization alone
does not establish that a real document set fits any configured resource limit.

Native syntax/provenance validation also retains one checked local source set in
its SourceAdmission ledger. Exact ordered snapshot equality (including URI/text)
reuses the previously built SourceStore; misses preserve admission, duplicate and
insertion checks before replacing it. Every consumer still checks its own origins,
mappings, tokens, nodes and environments. The local set never becomes the ledger's
union, so admitting a source elsewhere cannot make it visible to a guest.

The retained store is owned by the same append-only operation ledger and holds
immutable snapshots. Failed replacement keeps the previous set. Public stop/error
variants are unchanged. Each lookup pays one Work unit plus snapshot comparisons;
reused sets avoid repeated source-index allocations/searches. Provenance insertion
now uses the single-charge shared insertion path instead of charging snapshot
storage once for cloning and again for insertion. Regression tests retain the
historical canonical-order baseline with an explicit one-unit cold-probe allowance.

### Metered request source union and canonical parse policy

canonical registry の parse Work 上限は、request source union の未計上だった探索と新しい index・fingerprint の費用を含めた計上の修正に合わせ、700,000,000 から 720,000,000 へ明示的に変更した。旧上限では最大の annotation 文書の最終 tree validation が WorkLimit で停止した。上限を分けた診断実行で705,445,228 Work を測定したため、通常の canonical 生成では全 canonical page に適用する新しい上限を処理開始前に選ぶ（旧上限比約2.86%増、診断値に対する余裕約2.06%）。これは速度向上や旧上限での成功を意味せず、user 向け既定値、allocation 上限 550,000,000、途中停止・取消の契約は変更しない。局所回帰は `cargo test --locked -p nepl3-tools --test doc request_source_budget::` で検査する。

同じ変更で追加した規範文書を含む69ページの Markdown batch は、旧 output Work 上限 4,200,000,000 でも停止した。この batch は parse と独立した Budget であり、超過を request union の計上だけに帰属させない。別 registry による sizing 診断では、receipt 前 4,206,876,686 Work と receipt 60,227 bytes（合計 4,206,936,913 Work）を測定した。Markdown output Work のみを 4,250,000,000 へ明示的に変更し、allocation 4,000,000,000、Nodes 72,000,000、HTML output policy と他の上限は維持する。診断 registry の path・内容は execution identity に影響するため、診断出力は採用せず、正式 registry で全ページを再生成・検査する。
