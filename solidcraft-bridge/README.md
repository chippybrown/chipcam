# solidcraft-bridge: "ChipCAM"

A SolidCraft plugin (WebAssembly component, like other SolidCraft plugins) that hands the open,
saved design to ChipCAM.

- **Button:** Manage tab ribbon and File menu: **ChipCAM**. It runs straight away (no dialog).
- **What it does:** asks SolidCraft for the design's path (doc.info), then saves a copy of
  the design as it is right now, unsaved changes included, to `grant:handoff/chipcam-live.sc`
  (file.save). A plugin runs on a scratch copy of the session, so this does not save the design's
  own file and does not change the open design (no undo step). It then writes chipcam.json
  ({"design": "<path>.sc", "snapshot": "chipcam-live.sc", "unsaved": bool, ...}) into the
  handoff folder. ChipCAM reads the copy but keeps the design's own path for its name and
  <design>.cam.json. If the copy can't be written it falls back to the saved file.
- **Never saved:** the copy is still written, and ChipCAM opens it as the design.
- **Permissions it asks for:** command groups doc and file (file.save), read+write access to
  the handoff folder (a save needs read and write). Replacing the old "CAM Studio" plugin (id send-to-cam) needs these approved again.
- **ChipCAM side:** run chipcam --watch (it looks at the handoff folder twice a second, loads the
  design, and opens a browser tab only if none is already open).

The plugin is WebAssembly, so one build works on Windows, macOS and Linux. The handoff folder is the `handoff` folder inside ChipCAM's data folder (`chipcam paths` prints it).

Build: ./build.sh (needs Rust wasm32-unknown-unknown and wasm-tools) gives chipcam.zip.

Install:

    solidcraft-cli plugin.install '{"path":"chipcam.zip","dry_run":true}'
    solidcraft-cli --keep-plugin-approvals exec plugin.install '{"path":"chipcam.zip","approval":"..","archive":"..",
      "approve":{"command_groups":["doc","file"],"folders":[{"name":"handoff","path":"<ChipCAM data folder>/handoff","read":true,"write":true}]}}'
