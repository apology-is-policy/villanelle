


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
    2165:	74 38                	je     219f <vn2_call_exchange+0x4f>
    2167:	84 c0                	test   %al,%al
    2169:	75 34                	jne    219f <vn2_call_exchange+0x4f>
    216b:	48 8b 07             	mov    (%rdi),%rax
    216e:	48 c1 e6 05          	shl    $0x5,%rsi
    2172:	48 c1 e2 05          	shl    $0x5,%rdx
    2176:	c5 f8 10 44 30 08    	vmovups 0x8(%rax,%rsi,1),%xmm0
    217c:	c5 fc 10 0c 10       	vmovups (%rax,%rdx,1),%ymm1
    2181:	0f b6 0c 30          	movzbl (%rax,%rsi,1),%ecx
    2185:	48 8b 7c 30 18       	mov    0x18(%rax,%rsi,1),%rdi
    218a:	c5 fc 11 0c 30       	vmovups %ymm1,(%rax,%rsi,1)
    218f:	48 89 7c 10 18       	mov    %rdi,0x18(%rax,%rdx,1)
    2194:	c5 f8 11 44 10 08    	vmovups %xmm0,0x8(%rax,%rdx,1)
    219a:	88 0c 10             	mov    %cl,(%rax,%rdx,1)
    219d:	31 c0                	xor    %eax,%eax
    219f:	0f b6 c0             	movzbl %al,%eax
    21a2:	c5 f8 77             	vzeroupper
    21a5:	c3                   	ret

Disassembly of section .fini:
