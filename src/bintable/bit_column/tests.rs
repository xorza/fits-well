use crate::bintable::Table;
use crate::bintable::bit_vec::internals::bit_string;
use crate::bintable::column_data::ColumnData;
use crate::bintable::internals::table_header;
use crate::header_model::keywords;
use crate::internals::whole_column::WholeColumn;

#[test]
fn x_bit_column_unpacks_msb_first() {
    // One `12X` column, 2 bytes/row. 0xAB 0xCF = 1010_1011 1100_1111; the first
    // 12 bits MSB-first are 1010_1011_1100, and the ones past them are no bits of the row.
    let header = table_header(2, 1, &["12X"]);
    let table = Table::from_data(&header, vec![0xAB, 0xCF]).unwrap();
    let bits = table.column(0).unwrap().bits().unwrap();
    assert_eq!(bits.len(), 1);
    assert_eq!(bits.row(0), bit_string("101010111100").view());
    // The rows iterate by value and by reference, with an exact count.
    let rows: Vec<_> = table.column(0).unwrap().bits().unwrap().iter().collect();
    assert_eq!(rows, [bits.row(0)]);
    assert_eq!((&bits).into_iter().len(), 1);
    assert_eq!(bits.into_iter().next(), Some(bits.row(0)));
    assert_eq!(bits.get(0, 0), Some(true)); // first bit (MSB)
    assert_eq!(bits.get(0, 1), Some(false));
    assert_eq!(bits.get(0, 12), None); // past the 12 bits
    // Indexing: `bits.row(row)[col]` and `bits[(row, col)]` are the bit.
    assert!(bits.row(0)[0]);
    assert!(!bits.row(0)[1]);
    assert!(bits[(0, 0)]);
    assert!(!bits[(0, 1)]);
    // `raw()` gives the row's 12 bits, without the padding of its last byte.
    assert_eq!(
        table.column(0).unwrap().raw().unwrap(),
        ColumnData::Bit(bit_string("101010111100"))
    );
}

#[test]
fn vla_bit_column_unpacks_msb_first() {
    // A `1PX` column: row 0 = 12 bits (0xAB 0xC0), row 1 = 4 bits (0xF0), MSB-first.
    // One P descriptor (2 × i32) per row, and 3 heap bytes.
    let mut header = table_header(8, 2, &["1PX"]);
    header.set_internal(keywords::PCOUNT, 3);
    let mut data = Vec::new();
    data.extend_from_slice(&12i32.to_be_bytes()); // row 0: 12 bits …
    data.extend_from_slice(&0i32.to_be_bytes()); //        … at heap offset 0
    data.extend_from_slice(&4i32.to_be_bytes()); // row 1: 4 bits …
    data.extend_from_slice(&2i32.to_be_bytes()); //        … at heap offset 2
    data.extend_from_slice(&[0xAB, 0xC0, 0xF0]); // heap
    let table = Table::from_data(&header, data).unwrap();

    let rows = table.column(0).unwrap().vla_bits().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.row(0), bit_string("101010111100").view());
    // Jagged: row 1 is only 4 bits wide.
    assert_eq!(rows.row(1), bit_string("1111").view());
    assert_eq!(rows.row(1).len(), 4);
}
