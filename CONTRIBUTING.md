# Contributing to ChipCAM

Thanks for helping! ChipCAM is free, open-source CAM for CNC routers, built by a working woodshop. **Machinists, woodworkers, and Rust or JavaScript developers are all welcome**, and so are forks. You don't need to be a programmer to help.

ChipCAM is dual-licensed under **MIT OR Apache-2.0**. By contributing, you agree that your contribution is licensed under the same terms.

## Ways to help

- **Run it on your machine and tell us what happened.** Only the **Masso** post has been tested on a real machine so far. If you cut with LinuxCNC, Mach3/4, GRBL, grblHAL, FluidNC or a Fanuc-style controller, your report is one of the most valuable things you can send. **Always check G-code in a simulator or with an air cut first.**
- **Share a custom post** that works for your controller (see below).
- **Report bugs** in an [issue](https://github.com/chippybrown/chipcam/issues): your system, ChipCAM version, the design (`.sc`) and job (`.cam.json`) if you can share them, the exported G-code, and a screenshot.
- **Test on macOS.** The macOS build has not been run on real Mac hardware yet.
- **Improve docs**, write code, or **fork** ChipCAM for your own shop.

Feedback goes to GitHub Issues. Sales questions go to [sales@cormeg.com](mailto:sales@cormeg.com).

## Building and testing

You need Rust 1.88 or newer and Git. A fresh clone builds as it is.

```sh
# Fork on GitHub first, then clone your fork
git clone https://github.com/<your-username>/chipcam.git
cd chipcam
cargo build --release
cargo test --release
```

Try it with the example design (needs `solidcraft-cli` from a SolidCraft install to import `.sc` files):

```sh
target/release/chipcam examples/dado-box-16x16.sc
target/release/chipcam export examples/dado-box-16x16.sc --out nc/ --post linuxcnc
target/release/chipcam relief --out relief.nc
```

CI builds and tests on Ubuntu, macOS and Windows, and builds the SolidCraft plugin, for every pull request.

### How the code is laid out

| Path | What it is |
| --- | --- |
| `crates/cam-core` | Import, part recognition, `.cam.json` layout model, rest machining, toolpaths, **post processors** (`src/post.rs`), G-code parser for preview/sim. |
| `crates/cam-server` | The `chipcam` program: local HTTP server on `127.0.0.1:7842`, plus `export`, `capture`, `relief` and `paths` commands. |
| `web/` | Browser UI (Three.js, no build step): `app.js`, `sim.js`, `chip-theme.css`. |
| `vendor/chipcam-engine` | Vendored toolpath engine: toolpaths, G-code dialects (`setup.rs`), tool library, estimates. |
| `vendor/chipcam-nesting` | Vendored sheet nesting and face-up orientation. |
| `solidcraft-bridge/` | The SolidCraft "ChipCAM" button plugin (WebAssembly). |
| `docs/` | `architecture.md`, `cam-json.md`, `post-processors.md`. |

See [docs/architecture.md](docs/architecture.md) for how a design flows from import to G-code.

## Adding a Post-Processor for Your CNC Controller

ChipCAM keeps toolpaths separate from how they are written out. The post processor decides the dialect: file extension, comments, tool changes, arcs, end codes and so on. There are two ways to add support for a controller.

### 1. No code: write a custom `.post.json`

Most controllers can be handled with a small JSON file. Start from [`examples/posts/shop-mach3.post.json`](examples/posts/shop-mach3.post.json):

```json
{
  "name": "Shop Mach3",
  "base": "mach",
  "extension": "tap",
  "decimals": 3,
  "arcs": "ij",
  "safety_line": "G54 G40 G49 G80 G94",
  "dust_on": "M64 P2",
  "dust_off": "M65 P2"
}
```

- Put it next to your design, or in ChipCAM's `posts` folder (`%LOCALAPPDATA%\ChipCAM\posts` on Windows, `~/Library/Application Support/ChipCAM/posts` on macOS, `~/.local/share/ChipCAM/posts` on Linux). It then shows up in the post picker next to **Export**.
- `"base"` is the built-in post to start from: `masso`, `linuxcnc`, `mach`, `grbl`, `fanuc` or `marlin` (default `grbl`). Every other key is optional and only changes what you name. A misspelled key is an error, not ignored.
- Other useful keys: `comment` (`paren` / `semicolon`), `tool_change` (`m6` / `pause`), `tool_offset`, `end` (`M30` / `M2` / `none`), `line_numbers`, `percent`, `program_number`, `dwell`, `pause`, `arcs` (`ij` / `r` / `lines`), `units` (`mm` / `inch`), `decimals`, `park_g28`. The full table is in [docs/post-processors.md](docs/post-processors.md).
- Test it: `chipcam export examples/dado-box-16x16.sc --post shop-mach3`, then check the output in your controller's simulator or with an air cut.

If your post works well, please share the file in an issue or pull request (add it under `examples/posts/`) so other owners of that controller can use it.

### 2. Code: add a built-in post

If a controller can't be described by the custom-post keys, add a built-in post:

1. **Dialect:** the G-code dialects live in the vendored engine, `vendor/chipcam-engine/src/setup.rs` (`Dialect` and its `syntax()`, which describes how each dialect spells comments, tool changes, end codes and so on). Add or adjust a dialect there if needed.
2. **Name the post:** in `crates/cam-core/src/post.rs`:
   - add the id to `BUILTIN` (currently `["masso", "linuxcnc", "mach", "grbl", "fanuc"]`);
   - add a match arm in `builtin()` using the `def(id, name, label, dialect, tool_change, tested, note)` helper, including common spellings of the name;
   - leave `tested` as `false` unless it has actually run on that machine.
3. **Custom posts:** `parse_custom()` accepts the built-in ids plus `marlin` as a `base`. Update it and the docs if your post should be usable as a base.
4. **Golden test:** `crates/cam-core/tests/post_golden.rs` posts the `dado-box-16x16` design with every post and compares the result with files in `crates/cam-core/tests/golden/` (for example `linuxcnc-readable-sheet-2.nc`, `grbl-readable-sheet-2.nc`). Add a golden file for your post. To write or refresh golden files after a deliberate change, run the tests with `CHIPCAM_BLESS=1` and **review the diff carefully**. The Masso compact output must stay byte-identical unless the change is intentional.
5. **Docs:** add the post to the table in `docs/post-processors.md`, the README and `CHANGELOG.md` (under "Unreleased").
6. Run `cargo test --release`.

## Pull requests

1. Create a branch for your change.
2. Keep the PR focused on one fix or feature.
3. Run `cargo build --release` and `cargo test --release`.
4. Update docs and `CHANGELOG.md` when behavior changes.
5. Open the pull request against `chippybrown/chipcam` `main` and describe what changed and how you tested it.

## Be kind

Be respectful and patient. Questions from beginners are welcome, and safety first: nobody should run untested G-code on a machine without checking it.
