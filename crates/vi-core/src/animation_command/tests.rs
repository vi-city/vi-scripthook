use super::{ConstructorArgs, ExtendedControls};

#[test]
fn command_inputs_match_the_engine_copy_record() {
  let args = ConstructorArgs::new(
    0x1234,
    [1, 2],
    0.5,
    [4, 5, 6],
    [[0.0, 1.0, 0.0, 0.0]; 2],
    Some(ExtendedControls {
      values: [0.75, 0.125],
      option: 78,
      flags: 0b10101,
      pairs: [0x8877_6655_4433_2211, 2, 3],
    }),
  );
  assert_eq!(args.direction_options(), [5, 6, 4]);
  assert_eq!(
    args.blend_limits.map(f32::to_bits),
    [0.2_f32, 1.0_f32].map(f32::to_bits)
  );
  assert_eq!(args.source_flags, [1, 0]);
  assert_eq!(args.flags, [1, 0, 1, 0, 1]);
  assert_eq!(args.pairs[0], [0x4433_2211, 0x8877_6655, 0x4433_2211, 0x4433_2211]);
  assert_eq!(args.pairs[1], [2, 0, 2, 2]);
}
