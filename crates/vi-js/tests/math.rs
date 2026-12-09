//! The numbers a test here calls the game's are what its commands gave for the same values in the running game,
//! build 1.0.2.1 (2026-12-10), to four decimals.

use std::time::{Duration, Instant};

use vi_js::Engine;

/// Rounds what a test shows: a number, or the lanes of a vector or a quaternion.
const ROUNDED: &str = r#"
  const r = (value) =>
    typeof value === "number"
      ? +value.toFixed(4)
      : Object.fromEntries(Object.entries(value).map(([lane, number]) => [lane, +number.toFixed(4)]));
"#;

/// What the code comes to at once, as one line of JSON.
fn run(code: &str) -> String {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let source = format!("{ROUNDED}{code}");
  let id = engine.eval(&source, None, Instant::now()).expect("the code compiles");
  let value = engine.eval_result(id).expect("it finished at once");
  value.expect("it does not throw").replace(['\n', ' '], "")
}

#[test]
fn a_vector_is_reckoned_with_by_its_methods_and_none_changes_it() {
  let code = r#"
    const a = new Vector3(1, 2, 3);
    const b = Vector3.from({ x: 4, y: -5, z: 6 });
    const shown = {
      sum: a.add(b), difference: a.sub(b), scaled: a.scale(2), negative: a.neg(),
      dot: a.dot(b), cross: a.cross(b), length: r(new Vector3(3, 4, 12).length()),
      distance: r(a.distance(b)), flat: r(a.distance2d(b)), squared: a.distanceSquared(b),
      unit: r(new Vector3(0, 3, 4).normalize()), none: Vector3.zero.normalize(),
      same: [a.equals({ x: 1, y: 2, z: 3.0000001 }), a.equals(b)],
      text: `${new Vector3(1.23456, -2, 0)} ${new Vector2(0.5, 1)}`,
      plane: [new Vector2(3, 4).length(), new Vector2(1, 2).add({ x: 2, y: 2 }), new Vector2(1, 0).dot({ x: 5, y: 9 })],
      kept: [a.x, a.y, a.z, a instanceof Vector3, a.add(b) instanceof Vector3],
    };
    return shown;
  "#;
  let expected = concat!(
    r#"{"sum":{"x":5,"y":-3,"z":9},"difference":{"x":-3,"y":7,"z":-3},"scaled":{"x":2,"y":4,"z":6},"#,
    r#""negative":{"x":-1,"y":-2,"z":-3},"dot":12,"cross":{"x":27,"y":6,"z":-13},"length":13,"#,
    r#""distance":8.1854,"flat":7.6158,"squared":67,"unit":{"x":0,"y":0.6,"z":0.8},"none":{"x":0,"y":0,"z":0},"#,
    r#""same":[true,false],"text":"(1.235,-2,0)(0.5,1)","plane":[5,{"x":3,"y":4},5],"kept":[1,2,3,true,true]}"#
  );
  assert_eq!(run(code), expected);
}

#[test]
fn a_heading_and_an_angle_are_the_games() {
  let code = r#"
    return {
      headings: [[0, 1], [1, 0], [-1, 0], [0, -1], [1, 1]].map(([x, y]) => r(new Vector2(x, y).heading())),
      ofVector3: r(new Vector3(1, 0, 9).heading()),
      forward: r(Vector3.fromHeading(6.13069)),
      pitched: r(Vector3.fromHeading(0, Math.PI / 6)),
      between: r(new Vector3(1, 0, 0).angleTo({ x: 0, y: 2, z: 0 })),
      mixed: new Vector3(0, 0, 0).lerp({ x: 4, y: 8, z: 12 }, 0.25),
      wrapped: [4, -4, 7, -7, 3, 0].map((angle) => r(math.wrapAngle(angle))),
      world: r(math.toWorld({ x: 10, y: 20, z: 30 }, 0.5, { x: 1, y: 2, z: 3 })),
      local: r(math.toLocal({ x: 10, y: 20, z: 30 }, 0.5, { x: 9.91873, y: 22.23459, z: 33 })),
    };
  "#;
  let expected = concat!(
    r#"{"headings":[0,4.7124,1.5708,3.1416,5.4978],"ofVector3":4.7124,"#,
    r#""forward":{"x":0.1519,"y":0.9884,"z":0},"pitched":{"x":0,"y":0.866,"z":0.5},"between":1.5708,"#,
    r#""mixed":{"x":1,"y":2,"z":3},"wrapped":[-2.2832,2.2832,0.7168,-0.7168,3,0],"#,
    r#""world":{"x":9.9187,"y":22.2346,"z":33},"local":{"x":1,"y":2,"z":3}}"#
  );
  assert_eq!(run(code), expected);
}

#[test]
fn a_quaternion_turns_multiplies_and_takes_euler_angles_as_the_game_does() {
  let code = r#"
    const a = new Quaternion(0.1825742, 0.3651484, 0.5477226, 0.7302967);
    const b = { x: 0.5, y: -0.5, z: 0.5, w: 0.5 };
    const quarter = Quaternion.fromAxisAngle({ x: 0, y: 0, z: 2 }, Math.PI / 2);
    const turned = Quaternion.fromEuler({ x: 0.3, y: 0.5, z: 0.7 });
    return {
      axes: [{ x: 0.6, y: 0, z: 0 }, { x: 0, y: 0.6, z: 0 }, { x: 0, y: 0, z: 0.6 }].map((e) => r(Quaternion.fromEuler(e))),
      turned: r(turned), back: r(turned.toEuler()),
      product: r(a.mul(b)), other: r(Quaternion.from(b).mul(a)), conjugate: r(a.conjugate()),
      quarter: r(quarter), x: r(quarter.rotate({ x: 1, y: 0, z: 0 })), y: r(quarter.rotate(Vector3.forward)),
      undone: r(quarter.inverse().rotate(Vector3.right)),
      slerp: r(a.slerp(b, 0.25)), between: r(Quaternion.fromTo(Vector3.right, Vector3.forward)),
      heading: r(Quaternion.fromHeading(0.5).forward()),
    };
  "#;
  let expected = concat!(
    r#"{"axes":[{"x":0.2955,"y":0,"z":0,"w":0.9553},{"x":0,"y":0.2955,"z":0,"w":0.9553},"#,
    r#"{"x":0,"y":0,"z":0.2955,"w":0.9553}],"turned":{"x":0.0521,"y":0.2794,"z":0.3632,"w":0.8873},"#,
    r#""back":{"x":0.3,"y":0.5,"z":0.7},"product":{"x":0.9129,"y":0,"z":0.3651,"w":0.1826},"#,
    r#""other":{"x":0,"y":-0.3651,"z":0.9129,"w":0.1826},"conjugate":{"x":-0.1826,"y":-0.3651,"z":-0.5477,"w":0.7303},"#,
    r#""quarter":{"x":0,"y":0,"z":0.7071,"w":0.7071},"x":{"x":0,"y":1,"z":0},"y":{"x":-1,"y":0,"z":0},"#,
    r#""undone":{"x":0,"y":-1,"z":0},"slerp":{"x":0.2943,"y":0.1488,"z":0.5896,"w":0.7373},"#,
    r#""between":{"x":0,"y":0,"z":0.7071,"w":0.7071},"heading":{"x":-0.4794,"y":0.8776,"z":0}}"#
  );
  assert_eq!(run(code), expected);
}

#[test]
fn a_rotation_looks_along_a_direction_and_tells_its_own_axes() {
  let code = r#"
    const direction = new Vector3(1, 2, 0.5).normalize();
    const look = Quaternion.lookAt(direction);
    const tilted = Quaternion.fromEuler({ x: 0.3, y: 0.5, z: 0.7 });
    return {
      forward: look.forward().equals(direction, 1e-9), level: r(look.right().z), upright: look.up().z > 0,
      ahead: r(Quaternion.lookAt(Vector3.forward)), behind: r(Quaternion.lookAt({ x: 0, y: -1, z: 0 }).forward()),
      above: r(Quaternion.lookAt(Vector3.up).forward()),
      axes: [
        tilted.right().equals(tilted.rotate(Vector3.right), 1e-9),
        tilted.forward().equals(tilted.rotate(Vector3.forward), 1e-9),
        tilted.up().equals(tilted.rotate(Vector3.up), 1e-9),
      ],
      opposite: r(Quaternion.fromTo(Vector3.right, { x: -1, y: 0, z: 0 }).rotate(Vector3.right)),
      straightUp: r(Quaternion.fromEuler({ x: Math.PI / 2, y: 0, z: 0.4 }).toEuler()),
    };
  "#;
  let expected = concat!(
    r#"{"forward":true,"level":0,"upright":true,"ahead":{"x":0,"y":0,"z":0,"w":1},"#,
    r#""behind":{"x":0,"y":-1,"z":0},"above":{"x":0,"y":0,"z":1},"axes":[true,true,true],"#,
    r#""opposite":{"x":-1,"y":0,"z":0},"straightUp":{"x":1.5708,"y":0,"z":0.4}}"#
  );
  assert_eq!(run(code), expected);
}

#[test]
fn the_numbers_of_math_and_what_is_no_number_refused() {
  let code = r#"
    const refused = (make) => { try { make(); return false; } catch (error) { return error instanceof TypeError; } };
    return {
      clamp: [math.clamp(5, 0, 3), math.clamp(-1, 0, 3), math.clamp(2, 0, 3)],
      lerp: math.lerp(10, 20, 0.25), degrees: r(math.toDegrees(Math.PI / 2)), radians: r(math.toRadians(180)),
      difference: [r(math.angleDifference(3, -3)), r(math.angleDifference(0.2, 0.5))],
      towards: [math.moveTowards(0, 10, 3), math.moveTowards(9, 10, 3), math.moveTowards(0, -10, 3)],
      refused: [
        refused(() => new Vector3(1, "2", 3)), refused(() => new Vector3(1, 2, 3).add(5)),
        refused(() => Vector3.from({ x: 1, y: 2 })), refused(() => new Vector2(NaN, 0)),
        refused(() => Quaternion.from({ x: 0, y: 0, z: 0 })), refused(() => new Vector3(1, 2, 3)),
      ],
    };
  "#;
  let expected = concat!(
    r#"{"clamp":[3,0,2],"lerp":12.5,"degrees":90,"radians":3.1416,"difference":[0.2832,0.3],"#,
    r#""towards":[3,10,-3],"refused":[true,true,true,true,true,false]}"#
  );
  assert_eq!(run(code), expected);
}

#[test]
fn a_vector_that_passes_to_another_script_is_one_there_too() {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let now = Instant::now();
  let path = r#"
    export const ahead = (from) => ({
      was: from instanceof Vector3,
      at: from.add({ x: 0, y: 5, z: 0 }),
      turn: Quaternion.fromHeading(Math.PI),
      flat: new Vector2(3, 4),
    });
  "#;
  engine.run("path.js", path, now).expect("the script loads");
  let code = r#"
    const { ahead } = await import("script:path");
    const got = ahead(new Vector3(1, 2, 3));
    const classes = [got.at instanceof Vector3, got.turn instanceof Quaternion, got.flat instanceof Vector2];
    return [got.was, classes, got.at.scale(2), got.flat.length(), Math.round(got.turn.forward().y)];
  "#;
  let id = engine.eval(code, None, now).expect("the code compiles");
  let value = engine.eval_result(id).expect("it finished at once");
  assert_eq!(
    value.expect("it does not throw").replace(['\n', ' '], ""),
    r#"[true,[true,true,true],{"x":2,"y":14,"z":6},5,-1]"#
  );
}
