// Generated from riscv/machine/src/spec.rs by the `machine` crate — do not edit.
//
// Where each field of the device interface sits, and how to say it out loud.
// Include from a bench: `include "../bench/device_io.vh"

localparam DEVICE_BITS = 52;

localparam DEVOUT_READY_MSB = 51;
localparam DEVOUT_READY_LSB = 51;
localparam DEVOUT_RDATA_MSB = 50;
localparam DEVOUT_RDATA_LSB = 19;
localparam DEVOUT_IRQ_MSB = 18;
localparam DEVOUT_IRQ_LSB = 18;
localparam DEVOUT_TX_MSB = 17;
localparam DEVOUT_TX_LSB = 9;
localparam DEVOUT_HALT_MSB = 8;
localparam DEVOUT_HALT_LSB = 0;

// One line per transaction, in names rather than bits.
task automatic describe_out;
    input [DEVICE_BITS-1:0] v;
    input [31:0] addr;
    begin
        $display("%08x  ready %0d rdata %08x irq %0d tx %s halt %s", addr, v[DEVOUT_READY_MSB:DEVOUT_READY_LSB], v[DEVOUT_RDATA_MSB:DEVOUT_RDATA_LSB], v[DEVOUT_IRQ_MSB:DEVOUT_IRQ_LSB], v[DEVOUT_TX_MSB] ? $sformatf("%02x", v[DEVOUT_TX_LSB+7:DEVOUT_TX_LSB]) : "none", v[DEVOUT_HALT_MSB] ? $sformatf("%02x", v[DEVOUT_HALT_LSB+7:DEVOUT_HALT_LSB]) : "none");
    end
endtask
