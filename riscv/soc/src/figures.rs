//! Pictures more than one page wants, built once.
//!
//! A figure here reads its numbers from the table (`DEVICE_OUT`) instead of from a view, so the
//! reference tab and the zoom page draw the same word and cannot disagree about where a field
//! sits. What stays in a view is the prose around the picture — a table of notes, a sentence —
//! never the geometry.

use crate::machine::{bus_bits, DEVICE_OUT};
use crate::plot::{Bitfield, Field, Figure, Plot};
use crate::roles::Category;

/// Every device's reply, as one word, most significant field first. `bus` is the data bus the
/// fields are measured in, not the sum of their widths.
pub fn device_out(bus: u32) -> Figure {
    let width = bus_bits(bus);
    let mut hi = width;
    let mut fields = Vec::new();
    for (index, field) in DEVICE_OUT.iter().enumerate() {
        let lo = hi - field.repr.bits(bus);
        fields.push(Field {
            name: field.name.to_string(),
            hi: (hi - 1) as u16,
            lo: lo as u16,
            category: Category::nth(index),
        });
        hi = lo;
    }

    Figure {
        title: "Device bus reply".to_string(),
        caption: format!(
            "{width} bits, highest first. Every device hands back the same fields, packed into \
             one word."
        ),
        plot: Plot::Bitfield(Bitfield {
            width: width as u16,
            fields,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Machine, Pocket};

    #[test]
    fn the_wire_covers_every_bit_once() {
        let figure = device_out(Pocket::BUS);
        let Plot::Bitfield(bitfield) = &figure.plot else {
            panic!("the reply is a bitfield");
        };
        let covered: u32 = bitfield
            .fields
            .iter()
            .map(|field| u32::from(field.hi - field.lo) + 1)
            .sum();
        assert_eq!(covered, u32::from(bitfield.width));
        assert_eq!(bitfield.fields[0].hi, bitfield.width - 1, "highest first");
        assert_eq!(bitfield.fields.last().unwrap().lo, 0, "down to bit zero");
    }
}
