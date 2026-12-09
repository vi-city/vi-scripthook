/// `Vector2` and `Vector3`. A method gives a new vector and changes none.
///
/// The directions are the game's, read from the running game, build 1.0.2.1: x is right, y is forward and z is up,
/// and a heading turns about z from y towards -x, so that the heading of `(x, y)` is `atan2(-x, y)`, told from 0 up
/// to a whole turn as `GET_HEADING_FROM_VECTOR_2D` tells it. An entity's forward vector at the heading `h` is
/// `(-sin h, cos h, 0)`.
pub const SOURCE: &str = r#"
(() => {
  const TURN = 2 * Math.PI;
  const refused = (name, lanes) => new TypeError(`${name}: ${lanes} are numbers, and one given is not`);
  const heading = (x, y) => {
    const angle = Math.atan2(-x, y);
    return angle < 0 ? angle + TURN : angle;
  };
  // Three decimals at most: what is told is read by a person.
  const shown = (lane) => +lane.toFixed(3);

  class Vector2 {
    constructor(x = 0, y = 0) {
      if (typeof x !== "number" || typeof y !== "number" || x !== x || y !== y) throw refused("Vector2", "x and y");
      this.x = x;
      this.y = y;
    }
    static get zero() {
      return new Vector2(0, 0);
    }
    static from(value) {
      return new Vector2(value.x ?? NaN, value.y ?? NaN);
    }
    static fromHeading(heading) {
      return new Vector2(-Math.sin(heading), Math.cos(heading));
    }
    add(b) {
      return new Vector2(this.x + b.x, this.y + b.y);
    }
    sub(b) {
      return new Vector2(this.x - b.x, this.y - b.y);
    }
    scale(by) {
      return new Vector2(this.x * by, this.y * by);
    }
    neg() {
      return new Vector2(-this.x, -this.y);
    }
    dot(b) {
      return this.x * b.x + this.y * b.y;
    }
    length() {
      return Math.sqrt(this.x * this.x + this.y * this.y);
    }
    lengthSquared() {
      return this.x * this.x + this.y * this.y;
    }
    distance(b) {
      const [x, y] = [this.x - b.x, this.y - b.y];
      return Math.sqrt(x * x + y * y);
    }
    normalize() {
      const length = this.length();
      return length > 0 ? this.scale(1 / length) : new Vector2(0, 0);
    }
    lerp(b, t) {
      return new Vector2(this.x + (b.x - this.x) * t, this.y + (b.y - this.y) * t);
    }
    equals(b, tolerance = 1e-6) {
      return Math.abs(this.x - b.x) <= tolerance && Math.abs(this.y - b.y) <= tolerance;
    }
    heading() {
      return heading(this.x, this.y);
    }
    toString() {
      return `(${shown(this.x)}, ${shown(this.y)})`;
    }
  }

  class Vector3 {
    constructor(x = 0, y = 0, z = 0) {
      if (typeof x !== "number" || typeof y !== "number" || typeof z !== "number" || x !== x || y !== y || z !== z) {
        throw refused("Vector3", "x, y and z");
      }
      this.x = x;
      this.y = y;
      this.z = z;
    }
    static get zero() {
      return new Vector3(0, 0, 0);
    }
    static get right() {
      return new Vector3(1, 0, 0);
    }
    static get forward() {
      return new Vector3(0, 1, 0);
    }
    static get up() {
      return new Vector3(0, 0, 1);
    }
    static from(value) {
      return new Vector3(value.x ?? NaN, value.y ?? NaN, value.z ?? NaN);
    }
    static fromHeading(heading, pitch = 0) {
      const flat = Math.cos(pitch);
      return new Vector3(-Math.sin(heading) * flat, Math.cos(heading) * flat, Math.sin(pitch));
    }
    add(b) {
      return new Vector3(this.x + b.x, this.y + b.y, this.z + b.z);
    }
    sub(b) {
      return new Vector3(this.x - b.x, this.y - b.y, this.z - b.z);
    }
    scale(by) {
      return new Vector3(this.x * by, this.y * by, this.z * by);
    }
    neg() {
      return new Vector3(-this.x, -this.y, -this.z);
    }
    dot(b) {
      return this.x * b.x + this.y * b.y + this.z * b.z;
    }
    cross(b) {
      return new Vector3(this.y * b.z - this.z * b.y, this.z * b.x - this.x * b.z, this.x * b.y - this.y * b.x);
    }
    length() {
      return Math.sqrt(this.x * this.x + this.y * this.y + this.z * this.z);
    }
    lengthSquared() {
      return this.x * this.x + this.y * this.y + this.z * this.z;
    }
    distance(b) {
      const [x, y, z] = [this.x - b.x, this.y - b.y, this.z - b.z];
      return Math.sqrt(x * x + y * y + z * z);
    }
    distanceSquared(b) {
      const [x, y, z] = [this.x - b.x, this.y - b.y, this.z - b.z];
      return x * x + y * y + z * z;
    }
    distance2d(b) {
      const [x, y] = [this.x - b.x, this.y - b.y];
      return Math.sqrt(x * x + y * y);
    }
    normalize() {
      const length = this.length();
      return length > 0 ? this.scale(1 / length) : new Vector3(0, 0, 0);
    }
    lerp(b, t) {
      return new Vector3(this.x + (b.x - this.x) * t, this.y + (b.y - this.y) * t, this.z + (b.z - this.z) * t);
    }
    equals(b, tolerance = 1e-6) {
      return (
        Math.abs(this.x - b.x) <= tolerance && Math.abs(this.y - b.y) <= tolerance && Math.abs(this.z - b.z) <= tolerance
      );
    }
    angleTo(b) {
      const lengths = Math.sqrt(this.lengthSquared() * (b.x * b.x + b.y * b.y + b.z * b.z));
      return lengths > 0 ? Math.acos(Math.min(1, Math.max(-1, this.dot(b) / lengths))) : 0;
    }
    heading() {
      return heading(this.x, this.y);
    }
    toString() {
      return `(${shown(this.x)}, ${shown(this.y)}, ${shown(this.z)})`;
    }
  }

  globalThis.Vector2 = Vector2;
  globalThis.Vector3 = Vector3;
})();
"#;
