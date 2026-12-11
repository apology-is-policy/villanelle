


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002150 <vn2_call_exchange>:
    2150:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2154:	48 39 f0             	cmp    %rsi,%rax
    2157:	0f 96 c1             	setbe  %cl
    215a:	48 39 d0             	cmp    %rdx,%rax
    215d:	0f 96 c0             	setbe  %al
    2160:	08 c8                	or     %cl,%al
    2162:	48 39 d6             	cmp    %rdx,%rsi
    2165:	74 27                	je     218e <vn2_call_exchange+0x3e>
    2167:	84 c0                	test   %al,%al
    2169:	75 23                	jne    218e <vn2_call_exchange+0x3e>
    216b:	50                   	push   %rax
    216c:	48 8b 07             	mov    (%rdi),%rax
    216f:	48 c1 e6 05          	shl    $0x5,%rsi
    2173:	48 c1 e2 05          	shl    $0x5,%rdx
    2177:	48 01 c6             	add    %rax,%rsi
    217a:	48 01 c2             	add    %rax,%rdx
    217d:	48 89 f7             	mov    %rsi,%rdi
    2180:	48 89 d6             	mov    %rdx,%rsi
    2183:	e8 18 00 00 00       	call   21a0 <swap_distinct>
    2188:	31 c0                	xor    %eax,%eax
    218a:	48 83 c4 08          	add    $0x8,%rsp
    218e:	0f b6 c0             	movzbl %al,%eax
    2191:	c3                   	ret

Disassembly of section .fini:
