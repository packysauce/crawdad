// Fastest possible sanity check: run the machine under Verilator and print what it says.
#include <cstdio>
#include "Vpocket.h"
#include "Vpocket___024root.h"

int main() {
    Vpocket dut;
    dut.clk_i = 0;
    dut.rst_i = 1;
    for (int i = 0; i < 4; i++) { dut.clk_i = !dut.clk_i; dut.eval(); }
    dut.rst_i = 0;

    int printed = 0;
    bool halted = false;
    for (long cycle = 0; cycle < 100000 && !halted; cycle++) {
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
