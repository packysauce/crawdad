// The kernel build, as data: what the editor runs before a launch.
//
// F5 used to load whatever `kernel.bin` was already on disk, so editing the kernel and pressing F5
// debugged the previous image and nothing said so. The task is not a second build path: its
// arguments are the expansion of `$(SOC)` in the Makefile plus the job, and `scripts/check.mjs`
// compares this file with the Makefile and with `.cargo/config.toml` so the two cannot drift.
//
// Nothing here imports the editor, so the facts can be checked without a stub or an extension host.

/** The build the debugger waits for, and the name every `preLaunchTask` uses. */
export const KERNEL = {
  /** The definition type `contributes.taskDefinitions` declares. */
  type: "crawdad",
  /** The generator's job, as `riscv/soc/src/tasks.rs` names it. */
  job: "kernel",
  /** The label in the task list, and the value of every `preLaunchTask`. */
  label: "crawdad: build the kernel",
  /** `cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- kernel`, verbatim. */
  args: ["run", "--quiet", "--manifest-path", "riscv/soc/Cargo.toml", "--", "kernel"],
  /** The contributed problem matcher, by name; the manifest declares it. */
  matcher: "crawdad-rustc",
} as const;
