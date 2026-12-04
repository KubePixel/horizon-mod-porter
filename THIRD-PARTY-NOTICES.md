# Third-party notices

horizon-mod-porter is LGPL-3.0-or-later (see LICENSE). Part of its mapping data comes from other projects under their own licences, reproduced here as they require.

## Hopper (MIT)

Source: <https://github.com/hopper-rust/hopper> (the `library/` folder and survey). Imported by `tools/import_hopper.py` into:

- `docs/porting/java-map.hopper.tsv`, `docs/porting/java-map.hopper.unverified.tsv` (Java call and type mappings),
- `docs/porting/mixin-map.tsv` (Mixin target to hook), `docs/porting/event-map.tsv` (event to hook),
- `docs/porting/hopper-config-gui.md`, `docs/porting/wanted-apis.md` (config, GUI, key and type notes; the ranked gap list).

Every row keeps its origin in a `source` column (`hopper:library/<area>/<file>.toml`). The data was checked against a Horizon checkout before use; rows that could not be checked are in the `unverified` files and are only hints. Hopper is not affiliated with this project.

```
MIT License

Copyright (c) 2026 selfmonoraque5 and the Hopper contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
