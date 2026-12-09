/// The classes and `math` in TypeScript's notation, for the editor. A command takes anything with the lanes
/// (`Vector3Like`) and gives the class.
pub const DECLARED: &str = "\
type Vector2Like = { x: number; y: number };
type Vector3Like = { x: number; y: number; z: number };
/** Four numbers: a quaternion is one. */
type Vector4 = { x: number; y: number; z: number; w: number };

/** Two numbers. A method gives a new vector and changes none. */
declare class Vector2 {
  constructor(x?: number, y?: number);
  x: number;
  y: number;
  static readonly zero: Vector2;
  static from(value: Vector2Like): Vector2;
  /** The unit vector that looks along a heading: `(-sin, cos)`. */
  static fromHeading(heading: number): Vector2;
  add(b: Vector2Like): Vector2;
  sub(b: Vector2Like): Vector2;
  scale(by: number): Vector2;
  neg(): Vector2;
  dot(b: Vector2Like): number;
  length(): number;
  lengthSquared(): number;
  distance(b: Vector2Like): number;
  /** The same direction with the length 1; the zero vector stays zero. */
  normalize(): Vector2;
  /** The vector `t` of the way to `b`: this one at 0, `b` at 1. */
  lerp(b: Vector2Like, t: number): Vector2;
  equals(b: Vector2Like, tolerance?: number): boolean;
  /** The heading that looks along it, in radians from 0 up to a whole turn, as the game tells one. */
  heading(): number;
}

/**
 * A position or a direction: x is right, y is forward, z is up. A method gives a new vector and changes none. A
 * command gives its vectors as these, and takes any object with `x`, `y` and `z`.
 */
declare class Vector3 {
  constructor(x?: number, y?: number, z?: number);
  x: number;
  y: number;
  z: number;
  static readonly zero: Vector3;
  /** `(1, 0, 0)`. */
  static readonly right: Vector3;
  /** `(0, 1, 0)`. */
  static readonly forward: Vector3;
  /** `(0, 0, 1)`. */
  static readonly up: Vector3;
  static from(value: Vector3Like): Vector3;
  /** The unit vector that looks along a heading, raised by `pitch`: what an entity's forward vector is. */
  static fromHeading(heading: number, pitch?: number): Vector3;
  add(b: Vector3Like): Vector3;
  sub(b: Vector3Like): Vector3;
  scale(by: number): Vector3;
  neg(): Vector3;
  dot(b: Vector3Like): number;
  cross(b: Vector3Like): Vector3;
  length(): number;
  lengthSquared(): number;
  distance(b: Vector3Like): number;
  distanceSquared(b: Vector3Like): number;
  /** The distance on the ground, with the heights left out. */
  distance2d(b: Vector3Like): number;
  /** The same direction with the length 1; the zero vector stays zero. */
  normalize(): Vector3;
  /** The vector `t` of the way to `b`: this one at 0, `b` at 1. */
  lerp(b: Vector3Like, t: number): Vector3;
  equals(b: Vector3Like, tolerance?: number): boolean;
  /** The angle between the two directions, in radians from 0 to half a turn. */
  angleTo(b: Vector3Like): number;
  /** The heading that looks along it on the ground, in radians from 0 up to a whole turn, as the game tells one. */
  heading(): number;
}

/**
 * A rotation, as the game has them: it turns the right-handed way, and its Euler angles are those of
 * `quaternionFromEulerRadians`, the yaw about z done last. A method gives a new value and changes none. A command
 * gives a quaternion as a plain `Vector4`: `Quaternion.from` makes it one of these.
 */
declare class Quaternion {
  constructor(x?: number, y?: number, z?: number, w?: number);
  x: number;
  y: number;
  z: number;
  w: number;
  /** No turn at all. */
  static readonly identity: Quaternion;
  static from(value: Vector4): Quaternion;
  /** A turn by `angle` radians about `axis`, of any length. */
  static fromAxisAngle(axis: Vector3Like, angle: number): Quaternion;
  /** A turn about z: what an entity at this heading is turned by. */
  static fromHeading(heading: number): Quaternion;
  /** From a rotation in radians as `getEntityRotation` tells one: roll about y, then pitch about x, then yaw about z. */
  static fromEuler(rotation: Vector3Like): Quaternion;
  /** The shortest turn that takes the direction `from` to the direction `to`. */
  static fromTo(from: Vector3Like, to: Vector3Like): Quaternion;
  /** The rotation whose forward is `direction`, upright as `up` has it: `Vector3.up` unless given. */
  static lookAt(direction: Vector3Like, up?: Vector3Like): Quaternion;
  /** Both turns as one: `b`'s first, then this one's. */
  mul(b: Vector4): Quaternion;
  conjugate(): Quaternion;
  /** The turn back. */
  inverse(): Quaternion;
  dot(b: Vector4): number;
  length(): number;
  normalize(): Quaternion;
  /** The vector, turned. */
  rotate(vector: Vector3Like): Vector3;
  /** Where x, y and z point once turned. */
  right(): Vector3;
  forward(): Vector3;
  up(): Vector3;
  /** The rotation in radians that `fromEuler` takes. */
  toEuler(): Vector3;
  /** The rotation `t` of the way to `b` by the shorter way round, at an even pace. */
  slerp(b: Vector4, t: number): Quaternion;
  equals(b: Vector4, tolerance?: number): boolean;
}

/** The numbers beside the vectors. Angles are in radians. */
declare const math: {
  clamp(value: number, least: number, most: number): number;
  /** The number `t` of the way from `from` to `to`. */
  lerp(from: number, to: number, t: number): number;
  toRadians(degrees: number): number;
  toDegrees(radians: number): number;
  /** The same angle from just above minus half a turn to half a turn. */
  wrapAngle(angle: number): number;
  /** How far to turn from one angle to the other, by the shorter way round. */
  angleDifference(from: number, to: number): number;
  /** `from` moved towards `to` by `step` at most. */
  moveTowards(from: number, to: number, step: number): number;
  /** Where `offset` is in the world, for something at `position` turned by a quaternion or a heading. */
  toWorld(position: Vector3Like, rotation: Vector4 | number, offset: Vector3Like): Vector3;
  /** Where the world's `point` is for something at `position` turned by a quaternion or a heading. */
  toLocal(position: Vector3Like, rotation: Vector4 | number, point: Vector3Like): Vector3;
};
";
