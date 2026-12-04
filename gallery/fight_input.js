// Placeholder until the decoded command tables land (docs/move_input.md).
const PAD = { G: 1, P: 2, K: 4, F: 0x10, B: 0x20, D: 0x40, U: 0x80 };
export class Commands {
  constructor(F, eng) { this.F = F; this.eng = eng; }
  reset() {}
  // screen-relative raw state -> fighter-relative pad bits
  read(s) {
    const F = this.F;
    // facing right on screen when the opponent is to the right of the camera axis: 1P starts on the left
    const right = F.side === 0;
    let b = 0;
    if (s.g) b |= PAD.G; if (s.p) b |= PAD.P; if (s.k) b |= PAD.K;
    if (s.u) b |= PAD.U; if (s.d) b |= PAD.D;
    if (s.r) b |= right ? PAD.F : PAD.B; if (s.l) b |= right ? PAD.B : PAD.F;
    return b;
  }
}
