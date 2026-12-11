


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001c20 <vn2_call_exchange>:
    1c20:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1c24:	48 39 f0             	cmp    %rsi,%rax
    1c27:	0f 96 c1             	setbe  %cl
    1c2a:	48 39 d0             	cmp    %rdx,%rax
    1c2d:	0f 96 c0             	setbe  %al
    1c30:	08 c8                	or     %cl,%al
    1c32:	48 39 d6             	cmp    %rdx,%rsi
    1c35:	74 27                	je     1c5e <vn2_call_exchange+0x3e>
    1c37:	84 c0                	test   %al,%al
    1c39:	75 23                	jne    1c5e <vn2_call_exchange+0x3e>
    1c3b:	50                   	push   %rax
    1c3c:	48 8b 07             	mov    (%rdi),%rax
    1c3f:	48 c1 e6 05          	shl    $0x5,%rsi
    1c43:	48 01 c6             	add    %rax,%rsi
    1c46:	48 c1 e2 05          	shl    $0x5,%rdx
    1c4a:	48 01 c2             	add    %rax,%rdx
    1c4d:	48 89 f7             	mov    %rsi,%rdi
    1c50:	48 89 d6             	mov    %rdx,%rsi
    1c53:	e8 18 00 00 00       	call   1c70 <swap_distinct>
    1c58:	31 c0                	xor    %eax,%eax
    1c5a:	48 83 c4 08          	add    $0x8,%rsp
    1c5e:	0f b6 c0             	movzbl %al,%eax
    1c61:	c3                   	ret

Disassembly of section .fini:
