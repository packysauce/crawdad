# sim — five ways to look at the machine from outside

| crate | what | runs as |
|---|---|---|
| `ui/` | the gpui window: machine view, report, console | `make ui` |
| `vscode/` | the extension: tree views, preview pages, trace, an inline DAP | `make vscode` |
| `dap/` | the debug adapter, and the machine model it steps | inside the extension |
| `napi/` | the same model behind Node, for the extension's native path | `npm` build |
| `web/` | the same model as WebAssembly, for the published site | `make report`'s site build |

All five read `soc::Report` / the machine table. None of them owns a fact: if a number appears in a
panel it came from `riscv/soc/src/machine.rs`.

`board/sim/` is a different thing — iverilog running the whole SoC, APF framework included.
