


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001f80 <swap_phi_bytes>:
    1f80:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1f84:	48 39 f0             	cmp    %rsi,%rax
    1f87:	0f 96 c1             	setbe  %cl
    1f8a:	48 39 d0             	cmp    %rdx,%rax
    1f8d:	0f 96 c0             	setbe  %al
    1f90:	08 c8                	or     %cl,%al
    1f92:	48 39 d6             	cmp    %rdx,%rsi
    1f95:	74 31                	je     1fc8 <swap_phi_bytes+0x48>
    1f97:	84 c0                	test   %al,%al
    1f99:	75 2d                	jne    1fc8 <swap_phi_bytes+0x48>
    1f9b:	48 8b 07             	mov    (%rdi),%rax
    1f9e:	48 c1 e6 05          	shl    $0x5,%rsi
    1fa2:	48 c1 e2 05          	shl    $0x5,%rdx
    1fa6:	c5 fc 10 04 30       	vmovups (%rax,%rsi,1),%ymm0
    1fab:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    1fb1:	c5 fc 10 04 10       	vmovups (%rax,%rdx,1),%ymm0
    1fb6:	c5 fc 11 04 30       	vmovups %ymm0,(%rax,%rsi,1)
    1fbb:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    1fc1:	c5 fc 11 04 10       	vmovups %ymm0,(%rax,%rdx,1)
    1fc6:	31 c0                	xor    %eax,%eax
    1fc8:	0f b6 c0             	movzbl %al,%eax
    1fcb:	c5 f8 77             	vzeroupper
    1fce:	c3                   	ret

Disassembly of section .fini:
