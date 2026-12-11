


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002150 <vn2_call_exchange>:
    2150:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2154:	48 39 f0             	cmp    %rsi,%rax
    2157:	0f 97 c1             	seta   %cl
    215a:	48 39 d0             	cmp    %rdx,%rax
    215d:	0f 97 c0             	seta   %al
    2160:	20 c8                	and    %cl,%al
    2162:	48 39 d6             	cmp    %rdx,%rsi
    2165:	74 3b                	je     21a2 <vn2_call_exchange+0x52>
    2167:	84 c0                	test   %al,%al
    2169:	74 37                	je     21a2 <vn2_call_exchange+0x52>
    216b:	48 8b 0f             	mov    (%rdi),%rcx
    216e:	48 c1 e6 05          	shl    $0x5,%rsi
    2172:	48 c1 e2 05          	shl    $0x5,%rdx
    2176:	c5 f8 10 04 31       	vmovups (%rcx,%rsi,1),%xmm0
    217b:	c5 f8 10 0c 11       	vmovups (%rcx,%rdx,1),%xmm1
    2180:	c5 f8 11 0c 31       	vmovups %xmm1,(%rcx,%rsi,1)
    2185:	c5 f8 11 04 11       	vmovups %xmm0,(%rcx,%rdx,1)
    218a:	c5 f8 10 44 31 10    	vmovups 0x10(%rcx,%rsi,1),%xmm0
    2190:	c5 f8 10 4c 11 10    	vmovups 0x10(%rcx,%rdx,1),%xmm1
    2196:	c5 f8 11 4c 31 10    	vmovups %xmm1,0x10(%rcx,%rsi,1)
    219c:	c5 f8 11 44 11 10    	vmovups %xmm0,0x10(%rcx,%rdx,1)
    21a2:	34 01                	xor    $0x1,%al
    21a4:	0f b6 c0             	movzbl %al,%eax
    21a7:	c3                   	ret

Disassembly of section .fini:
