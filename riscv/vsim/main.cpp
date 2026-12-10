// Fastest possible sanity check: run the machine under Verilator and print what it says.
#include <cstdio>
#include "Vpocket.h"
#include "Vpocket___024root.h"

int main() {
    Vpocket dut;
    dut.clk_i = 0;
    dut.rst_i = 1;
    // Nobody is holding anything: the kernel under this harness takes no input.
    dut.keys_i = 0;
    for (int i = 0; i < 4; i++) { dut.clk_i = !dut.clk_i; dut.eval(); }
    dut.rst_i = 0;

    // The kernel runs three timer heartbeats and exits. A heartbeat is `clk / 1000` cycles, and
    // the machine's clock is 74.25 MHz, so the run needs 3 x 74,250 = 222,750 — the old 100,000
    // budget stopped a third of the way through and printed `never halted` on a machine that was
    // working. Six times the requirement is a quarter of a second of simulated time and still
    // runs in a moment under Verilator.
    const long budget = 1500000;
    int printed = 0;
    bool halted = false;
    for (long cycle = 0; cycle < budget && !halted; cycle++) {
        dut.clk_i = 0;
        dut.eval();
        dut.clk_i = 1;
        dut.eval();

        auto out = dut.output___05F;
        bool tx_tag   = (out >> 18) & 1;
        unsigned tx   = (out >> 10) & 0xff;
        bool halt_tag = (out >> 9) & 1;

        if (tx_tag) { printf("%c", (char)tx); printed++; }
        if (halt_tag) { halted = true; printf("\n[halted at cycle %ld, code %u]\n", cycle, out & 1); }
    }
    if (!halted) printf("\n[never halted]\n");
    return halted ? 0 : 1;
}
