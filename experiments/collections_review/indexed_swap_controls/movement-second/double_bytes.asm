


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
    2165:	74 31                	je     2198 <vn2_call_exchange+0x48>
    2167:	84 c0                	test   %al,%al
    2169:	75 2d                	jne    2198 <vn2_call_exchange+0x48>
    216b:	48 8b 07             	mov    (%rdi),%rax
    216e:	48 c1 e6 05          	shl    $0x5,%rsi
    2172:	48 c1 e2 05          	shl    $0x5,%rdx
    2176:	c5 fc 10 04 30       	vmovups (%rax,%rsi,1),%ymm0
    217b:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2181:	c5 fc 10 04 10       	vmovups (%rax,%rdx,1),%ymm0
    2186:	c5 fc 11 04 30       	vmovups %ymm0,(%rax,%rsi,1)
    218b:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2191:	c5 fc 11 04 10       	vmovups %ymm0,(%rax,%rdx,1)
    2196:	31 c0                	xor    %eax,%eax
    2198:	0f b6 c0             	movzbl %al,%eax
    219b:	c5 f8 77             	vzeroupper
    219e:	c3                   	ret

Disassembly of section .fini:
