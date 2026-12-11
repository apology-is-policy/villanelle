


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001ff0 <swap_bytes>:
    1ff0:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1ff4:	48 39 f0             	cmp    %rsi,%rax
    1ff7:	0f 97 c1             	seta   %cl
    1ffa:	48 39 d0             	cmp    %rdx,%rax
    1ffd:	0f 97 c0             	seta   %al
    2000:	20 c8                	and    %cl,%al
    2002:	48 39 d6             	cmp    %rdx,%rsi
    2005:	74 2f                	je     2036 <swap_bytes+0x46>
    2007:	84 c0                	test   %al,%al
    2009:	74 2b                	je     2036 <swap_bytes+0x46>
    200b:	48 8b 0f             	mov    (%rdi),%rcx
    200e:	48 c1 e6 05          	shl    $0x5,%rsi
    2012:	48 c1 e2 05          	shl    $0x5,%rdx
    2016:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    201b:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2021:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    2026:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    202b:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2031:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    2036:	34 01                	xor    $0x1,%al
    2038:	0f b6 c0             	movzbl %al,%eax
    203b:	c5 f8 77             	vzeroupper
    203e:	c3                   	ret

Disassembly of section .fini:
