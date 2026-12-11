# Glossary Map

## Contexts

- [サイト全体](./GLOSSARY.md): 四部構成と分野、利用者、Model と限定データ。どの Tool にも共通する言葉
- [材料](./docs/materials/GLOSSARY.md): コンクリートと鉄筋と鋼材と高力ボルト、H 形鋼の断面。複数の Tool が共有する
- [スラブ](./docs/slab/GLOSSARY.md): 長方形の RC スラブの形（内法スパン・スラブ厚）。RC スラブの Tool が共有する
- [必要スラブ厚さ](./docs/tools/slab-thickness/GLOSSARY.md): RC 二方向スラブ（四辺固定）の必要スラブ厚と等厚曲線
- [Kirchhoff 板](./docs/tools/kirchhoff-plate/GLOSSARY.md): 長方形の等厚な板（辺ごとに支持条件を選ぶ）の、等分布荷重によるたわみと応力の分布。解き方は材料に依らない
- [高力ボルト継手](./docs/tools/bolted-splice/GLOSSARY.md): H 形鋼の梁継手と柱継手（高力ボルト摩擦接合の添板継手）の継手の諸元と性能、継手リストと計算書
- [梁のせん断保証設計](./docs/tools/beam-shear/GLOSSARY.md): RC 造の梁 1 本の、両端が曲げ終局に達したときのせん断力と、せん断終局強度の検定値と判定、逆算
- [柱梁接合部のせん断保証設計](./docs/tools/joint-shear/GLOSSARY.md): RC 造の柱梁接合部 1 か所の、取り付く梁が曲げ終局に達したときの設計用せん断力と、せん断終局強度の検定値と判定（X・Y の方向ごと）、柱の Fc の逆算
- [スラブ設計](./docs/tools/slab-design/GLOSSARY.md): RC 規準と Kirchhoff 板の解析で、スラブを配筋まで設計する（将来。まだ言葉は無い）
- [地震応答](./docs/tools/seismic-response/GLOSSARY.md): 多質点モデルの地震応答
- [図（charta）](./crates/charta/GLOSSARY.md): グラフ描画のクレートの、Tool に依らない図の言葉（描く範囲、指した点）

材料の判断は `docs/materials/adr/`、スラブの共有の判断は `docs/slab/adr/`、各 Tool の固有の判断は `docs/tools/<tool>/adr/`、サイト全体の判断は `docs/adr/` に置く。charta の判断だけは、クレートと一緒に別リポジトリへ出せるよう `crates/charta/adr/` に置く。

ADR の名前は置き場の接頭辞と番号で、ファイル名も同じ: `site-0002`（`docs/adr/`）、`materials-0002`、`slab-0001`、`kirchhoff-plate-0008`、`slab-thickness-0001`、`bolted-splice-0001`、`beam-shear-0001`、`charta-0001`。接頭辞はフォルダ名（charta はクレート名）、サイト全体は `site`。番号は置き場ごとに続ける。参照は「ADR site-0002」と書き、置き場を文で添えない。

## Relationships

- **材料 → 各 Tool**: Tool は材料の言葉と型をそのまま使い、Tool の GLOSSARY で定義し直さない
- **スラブ → 各スラブ Tool**: 必要スラブ厚さとスラブ設計は、スラブの言葉と型をそのまま使い、Tool の GLOSSARY で定義し直さない
- **Kirchhoff 板 → スラブ設計**: スラブ設計は Kirchhoff 板の計算核と言葉（辺・支持条件・結果の量）を使い、定義し直さない。スラブの内法スパンを Kirchhoff 板の辺長として渡す（ADR slab-0001）
- **サイト全体 → 各 Tool**: 各 Tool の Model は、サイト全体で定義する Model の一種。呼ぶときは「必要スラブ厚さ Model」「地震応答 Model」のように修飾する
- **必要スラブ厚さ と Kirchhoff 板**: 互いに使わない。記号 w は必要スラブ厚さでは全荷重、Kirchhoff 板ではたわみを指す
- **高力ボルト継手 と Kirchhoff 板**: 互いに使わない。記号 My は Kirchhoff 板では y 方向の単位幅の曲げモーメント、高力ボルト継手では継手の短期許容曲げモーメント
- **材料 → 梁のせん断保証設計**: 鉄筋の種類だけは、材料の 4 種（許容応力度のあるもの）でなく、F・上限強度の倍率と高強度せん断補強筋を持つ 21 種を Tool の表に持つ。呼び名とコンクリートは材料のまま
- **梁のせん断保証設計 → 柱梁接合部のせん断保証設計**: 梁の曲げ（Mu上・Mu下）と梁の欄の言葉（主筋・スラブ筋・dt1・内法長さ L・案）をそのまま使う
- **梁のせん断保証設計 と 高力ボルト継手**: 互いに使わない。記号 Mu は梁のせん断保証設計では RC 梁の曲げ終局モーメント（上端引張・下端引張）、高力ボルト継手では継手の最大曲げ耐力
- **高力ボルト継手 → 限定データ**: 標準の継手の表は限定データ。表を読めないときも標準の決め方で継手の諸元を決める
- **図（charta） → 各 Tool**: charta は Tool の言葉を使わない。Tool の図は描く範囲と指した点の言葉をそのまま使い、点の値の量と求め方は Tool の言葉で書く
