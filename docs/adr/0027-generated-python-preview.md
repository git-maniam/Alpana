# 0027: Render preview of generated Python

**Status:** accepted (spec §9.8)

The Code tab's Python side shows a program generated from the model. The Render preview runs it
and shows the picture it draws. Edited and pasted Python is untrusted, so the preview must never
run it.

## Decision

- **Only generated programs run.** `alp_dac::graph::graph_program(&GraphSpec, GraphTarget)` is the
  only way to get a `GeneratedProgram`: the type has a private field and no public constructor, and
  `alp_dac::render::render_generated_python` accepts nothing else. The input is data (nodes,
  clusters, edges), and every label is written as a quoted ASCII literal.
- **The emitter lives in `alp-dac`.** `alp-sync` depends on `alp-dac`, so a newtype in `alp-sync`
  could not guard a function in `alp-dac`. `alp_sync::python` now only turns a `DiagramModel` into a
  `GraphSpec` and adds `program_for_model`; `for_model` is its text, so the shown program is the one
  that runs.
- **The program is rebuilt from the model when the button is pressed**, never taken from the text
  pane. Edits in the pane are not previewed (the preview pane says so) until they are applied through the
  redraw dialog (ADR-0026).
- **Same process rules as the Free Hand preview** (ADR-0018): direct argv, no shell, cleared
  environment, private temporary directory, own process group, 30 s timeout, 32 MB image cap.
- **One shared view state.** `alp_ui::python_preview::PythonPreview` runs the job on a worker
  thread, numbers each job and drops a result that is not the latest. The Free Hand canvas and the
  Code tab both use it; in the Code tab it fills the Python side of the preview pane at the right
  of the editor (CR-005, `PythonPreview::image`).
- **Names.** A node keeps its Mermaid id as its Python name when that is a plain identifier, not a
  Python keyword and not a name the program uses; otherwise it is `n<index>`.

## Rejected

- A `GeneratedProgram` newtype in `alp-sync`: `alp-dac` could not require it.
- A public `render(program_text)` marked hidden: nothing stops a caller passing pasted text.
- A sandbox profile for the interpreter: not needed while only generated text runs.

No new crate, so the macOS 12 minimum is unaffected.
