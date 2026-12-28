# Bad Piggies Editor

Edit Bad Piggies levels and saves in your browser or on Windows, macOS and Linux.

[Open in browser](https://lambdaed1th.github.io/badpiggies-editor/) |
[Download for desktop](https://github.com/LambdaEd1th/badpiggies-editor/releases) |
[Developer guide](DEVELOPMENT.md)

- **Levels:** Move objects, edit terrain and convert between `.bytes`, YAML and TOML.
- **Saves:** Edit `Progress.dat`, `.contraption` files and `Achievements.xml` in a table or as XML.
- **Unity:** Extract levels from `.unity3d` and `.assets` files or replace them with edited levels.

## Try a level

1. Download the [sample level](crates/core/tests/fixtures/v2.3.6/levels/Level_05_data.bytes) and open it with **File > Open Level File**.
2. Scroll to zoom, hold `Space` and drag to pan, or press `F` to fit the level.
3. Press `V` to move objects or `P` to draw terrain. Use **File > Export Level** to save a copy.

- **Tracing:** Drop a PNG, JPEG or WebP onto the level. Lock it to edit the terrain underneath. Drag the corners of an image or selected terrain to resize it; hold `Shift` to keep proportions. Reference images stay in the tab and are never exported.
- **Camera:** Open **View > Preview Route** to record the current view, drag numbered keyframes or preview the path. Custom paths need at least three keyframes for playback and game export. Shorter drafts can be saved as YAML or TOML.

## Run from source

Both apps use Rust, Native Shell and wgpu. Follow the [setup instructions](DEVELOPMENT.md#setup),
then run a command from the repository root.

| Task | Command |
|---|---|
| Run the desktop app | `cargo run -p badpiggies-editor-app` |
| Serve the Web app at [localhost:8080](http://127.0.0.1:8080/) | `./scripts/serve-web.sh` |
| Convert a level | `cargo run -p badpiggies-editor-app -- convert level.bytes level.yaml` |

## License

[AGPL-3.0-or-later](LICENSE). Game assets belong to Rovio Entertainment and are
not covered by this license.
