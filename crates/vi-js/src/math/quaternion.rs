/// `Quaternion`: a rotation. A method gives a new value and changes none.
///
/// As the game has them, read from the running game, build 1.0.2.1: a turn by `a` about a unit axis is
/// `(axis * sin(a / 2), cos(a / 2))`, it turns a vector the right-handed way (a quarter turn about z takes x to y,
/// `ROTATE_VECTOR_BY_QUATERNION`), and `a.mul(b)` is Hamilton's product, `b`'s turn first and then `a`'s
/// (`MULTIPLY_QUATERNIONS`). Euler angles are the three of `QUATERNION_FROM_EULER_RADIANS`: the roll about y is
/// done first, then the pitch about x, then the yaw about z, `qz * qx * qy`. `QUATERNION_FROM_EULER_ANGLES` is
/// another order, `qz * qy * qx`, and is not here.
pub const SOURCE: &str = r#"
(() => {
  const Vector3 = globalThis.Vector3;
  const shown = (lane) => +lane.toFixed(3);

  class Quaternion {
    constructor(x = 0, y = 0, z = 0, w = 1) {
      const numbers = typeof x === "number" && typeof y === "number" && typeof z === "number" && typeof w === "number";
      if (!numbers || x !== x || y !== y || z !== z || w !== w) {
        throw new TypeError("Quaternion: x, y, z and w are numbers, and one given is not");
      }
      this.x = x;
      this.y = y;
      this.z = z;
      this.w = w;
    }
    static get identity() {
      return new Quaternion(0, 0, 0, 1);
    }
    static from(value) {
      return new Quaternion(value.x ?? NaN, value.y ?? NaN, value.z ?? NaN, value.w ?? NaN);
    }
    static fromAxisAngle(axis, angle) {
      const unit = Vector3.from(axis).normalize();
      const sine = Math.sin(angle / 2);
      return new Quaternion(unit.x * sine, unit.y * sine, unit.z * sine, Math.cos(angle / 2));
    }
    static fromHeading(heading) {
      return new Quaternion(0, 0, Math.sin(heading / 2), Math.cos(heading / 2));
    }
    static fromEuler(rotation) {
      const [sx, cx] = [Math.sin(rotation.x / 2), Math.cos(rotation.x / 2)];
      const [sy, cy] = [Math.sin(rotation.y / 2), Math.cos(rotation.y / 2)];
      const [sz, cz] = [Math.sin(rotation.z / 2), Math.cos(rotation.z / 2)];
      return new Quaternion(
        cz * sx * cy - sz * cx * sy,
        cz * cx * sy + sz * sx * cy,
        cz * sx * sy + sz * cx * cy,
        cz * cx * cy - sz * sx * sy,
      );
    }
    // The shortest turn that takes the direction `from` to the direction `to`.
    static fromTo(from, to) {
      const [a, b] = [Vector3.from(from).normalize(), Vector3.from(to).normalize()];
      const cosine = a.dot(b);
      if (cosine < -0.999999) {
        // Opposite: half a turn about any axis across them.
        const across = Math.abs(a.x) < 0.9 ? a.cross(Vector3.right) : a.cross(Vector3.forward);
        return Quaternion.fromAxisAngle(across, Math.PI);
      }
      const axis = a.cross(b);
      return new Quaternion(axis.x, axis.y, axis.z, 1 + cosine).normalize();
    }
    // The rotation whose forward is `direction`, upright as `up` has it.
    static lookAt(direction, up = Vector3.up) {
      const forward = Vector3.from(direction).normalize();
      const right = forward.cross(up).normalize();
      if (right.lengthSquared() === 0) return Quaternion.fromTo(Vector3.forward, forward);
      const above = right.cross(forward);
      // The rotation matrix with the columns right, forward and above.
      const [m00, m10, m20] = [right.x, right.y, right.z];
      const [m01, m11, m21] = [forward.x, forward.y, forward.z];
      const [m02, m12, m22] = [above.x, above.y, above.z];
      const trace = m00 + m11 + m22;
      if (trace > 0) {
        const s = 2 * Math.sqrt(trace + 1);
        return new Quaternion((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, s / 4);
      }
      if (m00 > m11 && m00 > m22) {
        const s = 2 * Math.sqrt(1 + m00 - m11 - m22);
        return new Quaternion(s / 4, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s);
      }
      if (m11 > m22) {
        const s = 2 * Math.sqrt(1 + m11 - m00 - m22);
        return new Quaternion((m01 + m10) / s, s / 4, (m12 + m21) / s, (m02 - m20) / s);
      }
      const s = 2 * Math.sqrt(1 + m22 - m00 - m11);
      return new Quaternion((m02 + m20) / s, (m12 + m21) / s, s / 4, (m10 - m01) / s);
    }
    mul(b) {
      return new Quaternion(
        this.w * b.x + this.x * b.w + this.y * b.z - this.z * b.y,
        this.w * b.y - this.x * b.z + this.y * b.w + this.z * b.x,
        this.w * b.z + this.x * b.y - this.y * b.x + this.z * b.w,
        this.w * b.w - this.x * b.x - this.y * b.y - this.z * b.z,
      );
    }
    conjugate() {
      return new Quaternion(-this.x, -this.y, -this.z, this.w);
    }
    // The turn back: the conjugate, for a rotation.
    inverse() {
      const squared = this.dot(this);
      return new Quaternion(-this.x / squared, -this.y / squared, -this.z / squared, this.w / squared);
    }
    dot(b) {
      return this.x * b.x + this.y * b.y + this.z * b.z + this.w * b.w;
    }
    length() {
      return Math.sqrt(this.dot(this));
    }
    normalize() {
      const length = this.length();
      if (length === 0) return new Quaternion(0, 0, 0, 1);
      return new Quaternion(this.x / length, this.y / length, this.z / length, this.w / length);
    }
    rotate(vector) {
      const { x, y, z, w } = this;
      // Twice the cross of the axis part with the vector, then the vector with that and the cross with that added.
      const tx = 2 * (y * vector.z - z * vector.y);
      const ty = 2 * (z * vector.x - x * vector.z);
      const tz = 2 * (x * vector.y - y * vector.x);
      return new Vector3(
        vector.x + w * tx + (y * tz - z * ty),
        vector.y + w * ty + (z * tx - x * tz),
        vector.z + w * tz + (x * ty - y * tx),
      );
    }
    right() {
      const { x, y, z, w } = this;
      return new Vector3(1 - 2 * (y * y + z * z), 2 * (x * y + w * z), 2 * (x * z - w * y));
    }
    forward() {
      const { x, y, z, w } = this;
      return new Vector3(2 * (x * y - w * z), 1 - 2 * (x * x + z * z), 2 * (y * z + w * x));
    }
    up() {
      const { x, y, z, w } = this;
      return new Vector3(2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y));
    }
    toEuler() {
      const { x, y, z, w } = this;
      const pitch = Math.max(-1, Math.min(1, 2 * (y * z + w * x)));
      // Looking straight up or down, the roll and the yaw are one turn: all of it is told as yaw.
      if (Math.abs(pitch) > 0.999999) {
        return new Vector3(Math.asin(pitch), 0, Math.atan2(2 * (x * y + w * z), 1 - 2 * (y * y + z * z)));
      }
      return new Vector3(
        Math.asin(pitch),
        Math.atan2(-2 * (x * z - w * y), 1 - 2 * (x * x + y * y)),
        Math.atan2(-2 * (x * y - w * z), 1 - 2 * (x * x + z * z)),
      );
    }
    // By the shorter way round, at an even pace.
    slerp(b, t) {
      let cosine = this.dot(b);
      const side = cosine < 0 ? -1 : 1;
      cosine *= side;
      let [mine, theirs] = [1 - t, t];
      if (cosine < 0.9995) {
        const angle = Math.acos(cosine);
        const sine = Math.sin(angle);
        [mine, theirs] = [Math.sin((1 - t) * angle) / sine, Math.sin(t * angle) / sine];
      }
      theirs *= side;
      return new Quaternion(
        this.x * mine + b.x * theirs,
        this.y * mine + b.y * theirs,
        this.z * mine + b.z * theirs,
        this.w * mine + b.w * theirs,
      ).normalize();
    }
    equals(b, tolerance = 1e-6) {
      return (
        Math.abs(this.x - b.x) <= tolerance &&
        Math.abs(this.y - b.y) <= tolerance &&
        Math.abs(this.z - b.z) <= tolerance &&
        Math.abs(this.w - b.w) <= tolerance
      );
    }
    toString() {
      return `(${shown(this.x)}, ${shown(this.y)}, ${shown(this.z)}, ${shown(this.w)})`;
    }
  }

  globalThis.Quaternion = Quaternion;
})();
"#;
