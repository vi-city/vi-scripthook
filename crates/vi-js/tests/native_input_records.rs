// The mock checks the record pointers supplied by the generated wrappers and QuickJS.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;
use vi_natives::{SpatialContextPositions, Vector3, commands, types::Guid128};

const GUID: [u64; 2] = [0x1122_3344_5566_7788, 0x99AA_BBCC_DDEE_FF00];
const POSITIONS: SpatialContextPositions = SpatialContextPositions {
  primary: Vector3::new(1.25, -2.5, 3.75),
  secondary: Vector3::new(4.5, 5.0, -6.25),
};

unsafe fn input_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  let input = args[0];
  match hash {
    0x739C_E144_D3B9_8AE5 | 0xE42A_08FE_3A4C_3E6A | 0x6E17_5F50_E7EE_34E6 => {
      assert_eq!(input % 16, 0);
      // SAFETY: each command takes a reference to two GUID cells.
      assert_eq!(unsafe { *(input as *const [u64; 2]) }, GUID);
      if hash == 0x739C_E144_D3B9_8AE5 {
        ret[0] = 0xABCD;
      }
      if hash == 0x6E17_5F50_E7EE_34E6 {
        // SAFETY: the second argument is the entity output slot.
        unsafe { *(args[1] as *mut [u64; 2]) = [12, 34] };
        ret[0] = 1;
      }
    }
    0xBAC8_226E_D3D4_F272 => {
      assert_eq!(args.len(), 1);
      assert_eq!(input % 16, 0);
      // SAFETY: this command takes four cells containing two vectors.
      assert_eq!(unsafe { *(input as *const [u64; 4]) }, POSITIONS.to_cells());
      ret[0] = 1;
    }
    0xDDED_EFC9_1E01_4B73 => {
      assert_eq!(args.len(), 5);
      assert_eq!(args[..2], POSITIONS.primary.to_cells());
      assert_eq!(args[2], u64::from(0.75f32.to_bits()));
      assert_eq!(args[3] % 16, 0);
      // SAFETY: both entry points provide a writable vector and float32.
      unsafe {
        *(args[3] as *mut Vector3) = POSITIONS.secondary;
        *(args[4] as *mut f32) = -37.5;
      }
      ret[0] = 1;
    }
    0xAA93_83B0_DA81_FB6C => {
      assert_eq!(args.len(), 1);
      // SAFETY: this command takes a reference to the two-cell object handle.
      assert_eq!(unsafe { *(input as *const [u64; 2]) }, [42, 19]);
      ret[0] = 37;
    }
    0xFE12_A1B3_6E5B_0A71 => {
      assert_eq!(args.len(), 2);
      // SAFETY: the wrapper supplies the three contiguous DWORDs of StatId.
      assert_eq!(unsafe { *(input as *const [u32; 3]) }, [1, 2, 3]);
      assert_eq!(args[1], 4);
    }
    _ => panic!("unexpected command {hash:016X}"),
  }
}

#[test]
fn native_input_records_pass_checked_layouts_and_alignment() {
  vi_natives::set_invoker(input_handler).expect("the mock is installed");
  // SAFETY: this process uses the mock handler above.
  unsafe {
    assert_eq!(commands::get_scoped_descriptor_hash(&Guid128(GUID)), 0xABCD);
    assert!(commands::try_set_spatial_context_position_pair(&POSITIONS));
    let mut position = Vector3::default();
    let mut heading = 0.0;
    assert!(commands::try_get_spatial_match_pose(
      POSITIONS.primary,
      0.75,
      &mut position,
      &mut heading
    ));
    assert_eq!(position, POSITIONS.secondary);
    assert_eq!(heading.to_bits(), (-37.5f32).to_bits());
  }

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const guid = '112233445566778899AABBCCDDEEFF00';
       const [found, entity] = natives.tryResolveEntityFromRecordKey(guid);
       natives.applyScopedDescriptorKeyedUpdate(guid);
       natives.applyStatValueWithKeyTriple('00000002000000010000000000000003', 4);
       const primary = { x: 1.25, y: -2.5, z: 3.75 };
       const secondary = { x: 4.5, y: 5, z: -6.25 };
       const [matched, position, heading] = natives.tryGetSpatialMatchPose(primary, 0.75);
       let rejected = false;
       try { natives.trySetSpatialContextPositionPair({ primary }); }
       catch (error) { rejected = error instanceof TypeError; }
       return rejected && found && entity === '000000000000000C0000000000000022' &&
         natives.getScopedDescriptorHash(guid) === 0xABCDn &&
         natives.getObjectReferenceLinkedDword8('000000000000002A0000000000000013') === 37 &&
         matched && position.x === secondary.x && position.y === secondary.y && position.z === secondary.z &&
         heading === -37.5 &&
         natives.trySetSpatialContextPositionPair({ primary, secondary });",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
