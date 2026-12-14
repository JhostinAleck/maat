//! A seccomp filter that leaves a plugin without network sockets.
//!
//! Landlock restricts TCP but not UDP or raw sockets, so without network
//! access the plugin may only create Unix sockets. The filter is written as
//! classic BPF so that it can also reject the x32 system call ABI, which
//! shares the x86-64 audit architecture and would otherwise bypass it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Insn {
    pub(crate) code: u16,
    pub(crate) jt: u8,
    pub(crate) jf: u8,
    pub(crate) k: u32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Arch {
    audit: u32,
    socket: u32,
    io_uring_setup: u32,
    x32: bool,
}

pub(crate) const X86_64: Arch = Arch {
    audit: 0xC000_003E,
    socket: 41,
    io_uring_setup: 425,
    x32: true,
};
pub(crate) const AARCH64: Arch = Arch {
    audit: 0xC000_00B7,
    socket: 198,
    io_uring_setup: 425,
    x32: false,
};
pub(crate) const RISCV64: Arch = Arch {
    audit: 0xC000_00F3,
    socket: 198,
    io_uring_setup: 425,
    x32: false,
};

pub(crate) fn arch(name: &str) -> Option<Arch> {
    match name {
        "x86_64" => Some(X86_64),
        "aarch64" => Some(AARCH64),
        "riscv64" => Some(RISCV64),
        _ => None,
    }
}

const LD_ABS: u16 = 0x20;
const JEQ: u16 = 0x15;
const JGE: u16 = 0x35;
const RET: u16 = 0x06;

pub(crate) const NR: u32 = 0;
pub(crate) const ARCH: u32 = 4;
pub(crate) const ARG0: u32 = 16;
pub(crate) const X32_BIT: u32 = 0x4000_0000;

pub(crate) const KILL: u32 = 0x8000_0000;
pub(crate) const ALLOW: u32 = 0x7FFF_0000;
pub(crate) const AF_UNIX: u32 = 1;
pub(crate) const EAFNOSUPPORT: u32 = errno(97);
pub(crate) const ENOSYS: u32 = errno(38);

const fn errno(code: u32) -> u32 {
    0x0005_0000 | code
}

const fn op(code: u16, k: u32, jt: u8, jf: u8) -> Insn {
    Insn { code, jt, jf, k }
}

/// `socket` with any family but `AF_UNIX` fails with `EAFNOSUPPORT`;
/// `io_uring_setup`, which can create sockets on its own, fails with
/// `ENOSYS`; another architecture or the x32 ABI kills the process.
pub(crate) fn filter(arch: Arch) -> Vec<Insn> {
    let mut program = vec![
        op(LD_ABS, ARCH, 0, 0),
        op(JEQ, arch.audit, 1, 0),
        op(RET, KILL, 0, 0),
        op(LD_ABS, NR, 0, 0),
    ];
    if arch.x32 {
        program.extend([op(JGE, X32_BIT, 0, 1), op(RET, KILL, 0, 0)]);
    }
    program.extend([
        op(JEQ, arch.socket, 0, 3),
        op(LD_ABS, ARG0, 0, 0),
        op(JEQ, AF_UNIX, 3, 0),
        op(RET, EAFNOSUPPORT, 0, 0),
        op(JEQ, arch.io_uring_setup, 0, 1),
        op(RET, ENOSYS, 0, 0),
        op(RET, ALLOW, 0, 0),
    ]);
    program
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(program: &[Insn], audit: u32, nr: u32, arg0: u32) -> u32 {
        let mut acc = 0;
        let mut pc = 0;
        loop {
            let insn = program[pc];
            pc += 1;
            match insn.code {
                LD_ABS => {
                    acc = match insn.k {
                        NR => nr,
                        ARCH => audit,
                        ARG0 => arg0,
                        other => unreachable!("load at {other}"),
                    };
                }
                JEQ | JGE => {
                    let taken = if insn.code == JEQ {
                        acc == insn.k
                    } else {
                        acc >= insn.k
                    };
                    pc += usize::from(if taken { insn.jt } else { insn.jf });
                }
                RET => return insn.k,
                other => unreachable!("opcode {other:#x}"),
            }
        }
    }

    #[test]
    fn only_unix_sockets_can_be_created() {
        for arch in [X86_64, AARCH64, RISCV64] {
            let program = filter(arch);
            let socket = |family| run(&program, arch.audit, arch.socket, family);
            assert_eq!(socket(AF_UNIX), ALLOW);
            for family in [2, 10, 16, 17] {
                assert_eq!(socket(family), EAFNOSUPPORT, "family {family}");
            }
            assert_eq!(run(&program, arch.audit, arch.io_uring_setup, 0), ENOSYS);
            assert_eq!(run(&program, arch.audit, 0, 2), ALLOW, "read");
            assert_eq!(run(&program, arch.audit, 63, 2), ALLOW);
            assert_eq!(run(&program, 0x4000_0003, arch.socket, 2), KILL);
        }
    }

    #[test]
    fn the_x32_abi_is_rejected_on_x86_64() {
        let program = filter(X86_64);
        assert_eq!(
            run(&program, X86_64.audit, X32_BIT | X86_64.socket, 2),
            KILL
        );
        assert_eq!(run(&program, X86_64.audit, X32_BIT, AF_UNIX), KILL);
    }

    #[test]
    fn architectures_are_recognised_by_name() {
        assert_eq!(arch("x86_64").map(|a| a.socket), Some(41));
        assert_eq!(arch("aarch64").map(|a| a.socket), Some(198));
        assert!(arch("x86").is_none());
    }
}
