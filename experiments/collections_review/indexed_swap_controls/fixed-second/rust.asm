


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001fd0 <rust_checked_swap>:
    1fd0:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1fd4:	48 39 c6             	cmp    %rax,%rsi
    1fd7:	0f 93 c1             	setae  %cl
    1fda:	48 39 c2             	cmp    %rax,%rdx
    1fdd:	0f 93 c0             	setae  %al
    1fe0:	08 c8                	or     %cl,%al
    1fe2:	b8 01 00 00 00       	mov    $0x1,%eax
    1fe7:	75 32                	jne    201b <rust_checked_swap+0x4b>
    1fe9:	31 c0                	xor    %eax,%eax
    1feb:	48 39 d6             	cmp    %rdx,%rsi
    1fee:	74 2b                	je     201b <rust_checked_swap+0x4b>
    1ff0:	48 8b 0f             	mov    (%rdi),%rcx
    1ff3:	48 c1 e6 05          	shl    $0x5,%rsi
    1ff7:	48 c1 e2 05          	shl    $0x5,%rdx
    1ffb:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    2000:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2006:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    200b:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    2010:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2016:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    201b:	c5 f8 77             	vzeroupper
    201e:	c3                   	ret

Disassembly of section .fini:
