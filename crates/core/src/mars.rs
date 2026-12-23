//! The simulator: memory, processes and turns. Integers only, with no clock and no randomness of its
//! own, so a match comes out the same on every machine.

use serde::{Deserialize, Serialize};

use crate::asm::Warrior;
use crate::instr::{Instr, Mode, Modifier, Op};
use crate::rules::Rules;

/// Where the warriors start and who moves first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    /// The address of each warrior's first cell.
    pub positions: Vec<u32>,
    /// Index of the warrior that runs first in every turn.
    pub first: usize,
}

impl Setup {
    /// Places the warriors at random, at least `min_distance` apart. A seed always gives the same setup.
    pub fn random(rules: &Rules, fighters: usize, seed: u64) -> Setup {
        let mut random = Random(seed);
        let gap = rules.min_distance;
        let spare = rules.core_size - gap * fighters as u32;
        // Spread the spare cells between the warriors, then deal the places out.
        let mut offsets: Vec<u32> = (1..fighters).map(|_| random.below(spare + 1)).collect();
        offsets.sort_unstable();
        let base = random.below(rules.core_size);
        let mut positions = vec![base];
        for (i, offset) in offsets.iter().enumerate() {
            positions.push((base + offset + gap * (i as u32 + 1)) % rules.core_size);
        }
        for i in (1..positions.len()).rev() {
            positions.swap(i, random.below(i as u32 + 1) as usize);
        }
        Setup {
            positions,
            first: random.below(fighters as u32) as usize,
        }
    }

    /// Whether every warrior lies in memory, no closer to another than the rules allow.
    pub fn keeps_distance(&self, rules: &Rules) -> bool {
        let mut sorted = self.positions.clone();
        sorted.sort_unstable();
        let Some((&lowest, &highest)) = sorted.first().zip(sorted.last()) else {
            return true;
        };
        highest < rules.core_size
            && sorted
                .windows(2)
                .all(|pair| pair[1] - pair[0] >= rules.min_distance)
            && (sorted.len() == 1 || lowest + rules.core_size - highest >= rules.min_distance)
    }
}

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `0..limit`.
    fn below(&mut self, limit: u32) -> u32 {
        ((u128::from(self.next()) * u128::from(limit)) >> 64) as u32
    }
}

/// Sees a match as it happens.
pub trait Watch {
    /// `who` is about to run `instr` at `address`.
    fn execute(&mut self, _turn: u32, _address: u32, _instr: Instr, _who: usize) {}
    /// `who` wrote the cell at `address`.
    fn write(&mut self, turn: u32, address: u32, who: usize);
    /// `who` ran out of processes; the last one stopped at `address`.
    fn death(&mut self, turn: u32, address: u32, who: usize);
}

/// Watches nothing, at no cost.
impl Watch for () {
    fn write(&mut self, _: u32, _: u32, _: usize) {}
    fn death(&mut self, _: u32, _: u32, _: usize) {}
}

/// A warrior's processes, oldest first, in a ring that never grows.
struct Queue {
    ring: Box<[u16]>,
    head: usize,
    len: usize,
}

impl Queue {
    fn new(capacity: u32, start: u16) -> Queue {
        let mut ring = vec![0; capacity as usize].into_boxed_slice();
        ring[0] = start;
        Queue {
            ring,
            head: 0,
            len: 1,
        }
    }

    fn pop(&mut self) -> u16 {
        let pc = self.ring[self.head];
        self.head += 1;
        if self.head == self.ring.len() {
            self.head = 0;
        }
        self.len -= 1;
        pc
    }

    /// Adds a process unless the warrior already has all it may have.
    fn push(&mut self, pc: u32) {
        if self.len == self.ring.len() {
            return;
        }
        let mut at = self.head + self.len;
        if at >= self.ring.len() {
            at -= self.ring.len();
        }
        self.ring[at] = pc as u16;
        self.len += 1;
    }

    fn iter(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.len).map(|i| self.ring[(self.head + i) % self.ring.len()])
    }
}

/// `owner` and `guard` hold a warrior's index plus one, or this.
const NOBODY: u8 = 0;

/// A match in progress.
pub struct Match {
    size: u32,
    max_turns: u32,
    extensions: bool,
    core: Box<[Instr]>,
    /// Who last wrote each cell; kept up to date only with `extensions`.
    owner: Box<[u8]>,
    guard: Box<[u8]>,
    queues: Vec<Queue>,
    /// Indices of the living warriors, in the order they run.
    order: Vec<usize>,
    /// Whether the match began with one warrior, which then runs alone.
    solo: bool,
    /// The turn each warrior died in.
    deaths: Vec<Option<u32>>,
    turn: u32,
}

impl Match {
    /// Loads the warriors.
    ///
    /// # Panics
    /// If there is not one position for each warrior, or a position lies outside memory.
    pub fn new(rules: &Rules, warriors: &[&Warrior], setup: &Setup) -> Match {
        assert_eq!(warriors.len(), setup.positions.len());
        let size = rules.core_size;
        let cells = size as usize;
        let mut core = vec![Instr::EMPTY; cells].into_boxed_slice();
        let kept = if rules.extensions { cells } else { 0 };
        let mut owner = vec![NOBODY; kept].into_boxed_slice();
        let mut queues = Vec::with_capacity(warriors.len());
        for (who, (warrior, &position)) in warriors.iter().zip(&setup.positions).enumerate() {
            assert!(position < size);
            for (i, &instr) in warrior.code.iter().enumerate() {
                let address = (position as usize + i) % cells;
                core[address] = instr;
                if rules.extensions {
                    owner[address] = who as u8 + 1;
                }
            }
            let start = (position + warrior.start) % size;
            queues.push(Queue::new(rules.max_processes, start as u16));
        }
        let count = warriors.len();
        Match {
            size,
            max_turns: rules.max_turns,
            extensions: rules.extensions,
            core,
            owner,
            guard: vec![NOBODY; kept].into_boxed_slice(),
            queues,
            order: (0..count).map(|i| (setup.first + i) % count).collect(),
            solo: count == 1,
            deaths: vec![None; count],
            turn: 0,
        }
    }

    pub fn core(&self) -> &[Instr] {
        &self.core
    }

    /// Turns begun so far.
    pub fn turn(&self) -> u32 {
        self.turn
    }

    /// The addresses `who` will run, next first.
    pub fn queue(&self, who: usize) -> Vec<u32> {
        self.queues[who].iter().map(u32::from).collect()
    }

    pub fn fighters(&self) -> usize {
        self.queues.len()
    }

    pub fn processes(&self, who: usize) -> u32 {
        self.queues[who].len as u32
    }

    pub fn alive(&self, who: usize) -> bool {
        self.deaths[who].is_none()
    }

    /// The turn `who` died in, counted from 1.
    pub fn death(&self, who: usize) -> Option<u32> {
        self.deaths[who]
    }

    pub fn is_over(&self) -> bool {
        self.turn >= self.max_turns || self.order.len() <= usize::from(!self.solo)
    }

    /// The only warrior left, if the others are dead.
    pub fn winner(&self) -> Option<usize> {
        match self.order[..] {
            [last] if !self.solo => Some(last),
            _ => None,
        }
    }

    /// Plays to the end.
    pub fn run(&mut self) {
        self.run_watched(u32::MAX, &mut ());
    }

    /// Plays at most `turns` more turns.
    pub fn run_turns(&mut self, turns: u32) {
        self.run_watched(turns, &mut ());
    }

    /// Plays at most `turns` more turns, telling `watch` what happens.
    pub fn run_watched<W: Watch>(&mut self, turns: u32, watch: &mut W) {
        if self.extensions {
            self.advance::<true, W>(turns, watch);
        } else {
            self.advance::<false, W>(turns, watch);
        }
    }

    fn advance<const EXT: bool, W: Watch>(&mut self, turns: u32, watch: &mut W) {
        let until = self.max_turns.min(self.turn.saturating_add(turns));
        let fewest = usize::from(!self.solo);
        while self.turn < until && self.order.len() > fewest {
            self.turn += 1;
            let mut next = 0;
            while next < self.order.len() {
                let who = self.order[next];
                let pc = self.queues[who].pop();
                self.step::<EXT, W>(who, u32::from(pc), watch);
                if self.queues[who].len > 0 {
                    next += 1;
                    continue;
                }
                self.deaths[who] = Some(self.turn);
                self.order.remove(next);
                watch.death(self.turn, u32::from(pc), who);
                if self.order.len() == fewest {
                    break;
                }
            }
        }
    }

    fn plus(&self, a: u32, b: u32) -> u32 {
        let sum = a + b;
        if sum >= self.size {
            sum - self.size
        } else {
            sum
        }
    }

    fn minus(&self, a: u32, b: u32) -> u32 {
        if a >= b { a - b } else { a + self.size - b }
    }

    /// Every change to memory goes through here.
    fn store<const EXT: bool, W: Watch>(
        &mut self,
        who: usize,
        address: u32,
        cell: Instr,
        watch: &mut W,
    ) {
        let at = address as usize;
        if EXT {
            let me = who as u8 + 1;
            let guard = self.guard[at];
            if guard != NOBODY && guard != me {
                self.guard[at] = NOBODY;
                return;
            }
            self.owner[at] = me;
        }
        self.core[at] = cell;
        watch.write(self.turn, address, who);
    }

    /// Works out one operand: the address it means and a copy of the cell there, taken before any
    /// increment.
    fn operand<const EXT: bool, W: Watch>(
        &mut self,
        who: usize,
        pc: u32,
        mode: Mode,
        value: u16,
        watch: &mut W,
    ) -> (u32, Instr) {
        if mode == Mode::Immediate {
            return (pc, self.core[pc as usize]);
        }
        let direct = self.plus(pc, u32::from(value));
        let mut pointer = self.core[direct as usize];
        match mode {
            Mode::Immediate | Mode::Direct => return (direct, pointer),
            Mode::DecrementA => pointer.a = self.minus(u32::from(pointer.a), 1) as u16,
            Mode::DecrementB => pointer.b = self.minus(u32::from(pointer.b), 1) as u16,
            _ => {}
        }
        if matches!(mode, Mode::DecrementA | Mode::DecrementB) {
            self.store::<EXT, W>(who, direct, pointer, watch);
            // A guard may have kept the old value.
            pointer = self.core[direct as usize];
        }
        let offset = match mode {
            Mode::IndirectA | Mode::DecrementA | Mode::IncrementA => pointer.a,
            _ => pointer.b,
        };
        let address = self.plus(direct, u32::from(offset));
        let cell = self.core[address as usize];
        match mode {
            Mode::IncrementA => {
                pointer.a = self.plus(u32::from(pointer.a), 1) as u16;
                self.store::<EXT, W>(who, direct, pointer, watch);
            }
            Mode::IncrementB => {
                pointer.b = self.plus(u32::from(pointer.b), 1) as u16;
                self.store::<EXT, W>(who, direct, pointer, watch);
            }
            _ => {}
        }
        (address, cell)
    }

    /// Runs one instruction of `who` and puts what follows it in the queue.
    fn step<const EXT: bool, W: Watch>(&mut self, who: usize, pc: u32, watch: &mut W) {
        let instr = self.core[pc as usize];
        watch.execute(self.turn, pc, instr, who);
        let (a_at, a) = self.operand::<EXT, W>(who, pc, instr.a_mode, instr.a, watch);
        let (b_at, b) = self.operand::<EXT, W>(who, pc, instr.b_mode, instr.b, watch);
        let next = self.plus(pc, 1);
        let modifier = instr.modifier;

        match instr.op {
            Op::Dat => {}
            Op::Nop => self.queues[who].push(next),
            Op::Mov => {
                let mut cell = self.core[b_at as usize];
                match modifier {
                    Modifier::A => cell.a = a.a,
                    Modifier::B => cell.b = a.b,
                    Modifier::AB => cell.b = a.a,
                    Modifier::BA => cell.a = a.b,
                    Modifier::F => (cell.a, cell.b) = (a.a, a.b),
                    Modifier::X => (cell.a, cell.b) = (a.b, a.a),
                    Modifier::I => cell = a,
                }
                self.store::<EXT, W>(who, b_at, cell, watch);
                self.queues[who].push(next);
            }
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod => {
                let mut cell = self.core[b_at as usize];
                let (for_a, for_b) = sources(modifier, a);
                let mut whole = true;
                let mut changed = false;
                for (source, old, field) in [(for_a, b.a, &mut cell.a), (for_b, b.b, &mut cell.b)] {
                    let Some(source) = source else { continue };
                    match self.arithmetic(instr.op, u32::from(old), u32::from(source)) {
                        Some(value) => {
                            *field = value as u16;
                            changed = true;
                        }
                        None => whole = false,
                    }
                }
                if changed {
                    self.store::<EXT, W>(who, b_at, cell, watch);
                }
                // Dividing by zero ends the process, though the other field is still written.
                if whole {
                    self.queues[who].push(next);
                }
            }
            Op::Jmp => self.queues[who].push(a_at),
            Op::Jmz | Op::Jmn => {
                let zero = is_zero(modifier, b);
                let jump = zero == (instr.op == Op::Jmz);
                self.queues[who].push(if jump { a_at } else { next });
            }
            Op::Djn => {
                let mut cell = self.core[b_at as usize];
                let mut seen = b;
                if !matches!(modifier, Modifier::B | Modifier::AB) {
                    cell.a = self.minus(u32::from(cell.a), 1) as u16;
                    seen.a = self.minus(u32::from(seen.a), 1) as u16;
                }
                if !matches!(modifier, Modifier::A | Modifier::BA) {
                    cell.b = self.minus(u32::from(cell.b), 1) as u16;
                    seen.b = self.minus(u32::from(seen.b), 1) as u16;
                }
                self.store::<EXT, W>(who, b_at, cell, watch);
                self.queues[who].push(if is_zero(modifier, seen) { next } else { a_at });
            }
            Op::Spl => {
                self.queues[who].push(next);
                self.queues[who].push(a_at);
            }
            Op::Seq | Op::Sne => {
                let equal = match modifier {
                    Modifier::A => a.a == b.a,
                    Modifier::B => a.b == b.b,
                    Modifier::AB => a.a == b.b,
                    Modifier::BA => a.b == b.a,
                    Modifier::F => (a.a, a.b) == (b.a, b.b),
                    Modifier::X => (a.a, a.b) == (b.b, b.a),
                    Modifier::I => a == b,
                };
                self.skip_if(who, next, equal == (instr.op == Op::Seq));
            }
            Op::Slt => {
                let less = match modifier {
                    Modifier::A => a.a < b.a,
                    Modifier::B => a.b < b.b,
                    Modifier::AB => a.a < b.b,
                    Modifier::BA => a.b < b.a,
                    Modifier::F | Modifier::I => a.a < b.a && a.b < b.b,
                    Modifier::X => a.a < b.b && a.b < b.a,
                };
                self.skip_if(who, next, less);
            }
            Op::Swp => {
                // Only the named fields change, and B's cell is read again after A's was written:
                // both may be the same cell, and the operands may just have counted in them.
                let mut cell = self.core[a_at as usize];
                match modifier {
                    Modifier::A => cell.a = b.a,
                    Modifier::B => cell.b = b.b,
                    Modifier::AB => cell.a = b.b,
                    Modifier::BA => cell.b = b.a,
                    Modifier::F => (cell.a, cell.b) = (b.a, b.b),
                    Modifier::X => (cell.a, cell.b) = (b.b, b.a),
                    Modifier::I => cell = b,
                }
                self.store::<EXT, W>(who, a_at, cell, watch);
                let mut cell = self.core[b_at as usize];
                match modifier {
                    Modifier::A => cell.a = a.a,
                    Modifier::B => cell.b = a.b,
                    Modifier::AB => cell.b = a.a,
                    Modifier::BA => cell.a = a.b,
                    Modifier::F => (cell.a, cell.b) = (a.a, a.b),
                    Modifier::X => (cell.a, cell.b) = (a.b, a.a),
                    Modifier::I => cell = a,
                }
                self.store::<EXT, W>(who, b_at, cell, watch);
                self.queues[who].push(next);
            }
            Op::Jme => {
                let owner = if EXT {
                    self.owner[b_at as usize]
                } else {
                    NOBODY
                };
                let enemy = owner != NOBODY && owner != who as u8 + 1;
                self.queues[who].push(if enemy { a_at } else { next });
            }
            Op::Grd => {
                if EXT {
                    self.guard[a_at as usize] = who as u8 + 1;
                }
                self.queues[who].push(next);
            }
        }
    }

    fn skip_if(&mut self, who: usize, next: u32, skip: bool) {
        let to = if skip { self.plus(next, 1) } else { next };
        self.queues[who].push(to);
    }

    /// `old op source`, or nothing when it would divide by zero.
    fn arithmetic(&self, op: Op, old: u32, source: u32) -> Option<u32> {
        match op {
            Op::Add => Some(self.plus(old, source)),
            Op::Sub => Some(self.minus(old, source)),
            Op::Mul => Some(old * source % self.size),
            Op::Div => old.checked_div(source),
            _ => old.checked_rem(source),
        }
    }

    /// A fingerprint of everything that decides how the match goes on. Equal on every machine.
    pub fn fingerprint(&self) -> u64 {
        let mut hash = Fnv::default();
        hash.add(&self.turn.to_le_bytes());
        for cell in &self.core {
            hash.add(&cell.to_bytes());
        }
        hash.add(&self.owner);
        hash.add(&self.guard);
        for (queue, death) in self.queues.iter().zip(&self.deaths) {
            hash.add(&death.unwrap_or(0).to_le_bytes());
            hash.add(&(queue.len as u32).to_le_bytes());
            for pc in queue.iter() {
                hash.add(&pc.to_le_bytes());
            }
        }
        hash.0
    }
}

/// Which fields of the A cell go into the target's A field and B field.
fn sources(modifier: Modifier, a: Instr) -> (Option<u16>, Option<u16>) {
    match modifier {
        Modifier::A => (Some(a.a), None),
        Modifier::B => (None, Some(a.b)),
        Modifier::AB => (None, Some(a.a)),
        Modifier::BA => (Some(a.b), None),
        Modifier::F | Modifier::I => (Some(a.a), Some(a.b)),
        Modifier::X => (Some(a.b), Some(a.a)),
    }
}

/// Whether the fields a conditional jump looks at are all zero.
fn is_zero(modifier: Modifier, cell: Instr) -> bool {
    match modifier {
        Modifier::A | Modifier::BA => cell.a == 0,
        Modifier::B | Modifier::AB => cell.b == 0,
        Modifier::F | Modifier::X | Modifier::I => cell.a == 0 && cell.b == 0,
    }
}

/// FNV-1a, 64 bits.
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn add(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
