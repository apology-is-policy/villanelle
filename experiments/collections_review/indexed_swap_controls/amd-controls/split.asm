


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001f90 <swap_split>:
    1f90:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1f94:	48 39 f0             	cmp    %rsi,%rax
    1f97:	0f 96 c1             	setbe  %cl
    1f9a:	48 39 d0             	cmp    %rdx,%rax
    1f9d:	0f 96 c0             	setbe  %al
    1fa0:	08 c8                	or     %cl,%al
    1fa2:	48 39 d6             	cmp    %rdx,%rsi
    1fa5:	74 3b                	je     1fe2 <swap_split+0x52>
    1fa7:	84 c0                	test   %al,%al
    1fa9:	75 37                	jne    1fe2 <swap_split+0x52>
    1fab:	48 8b 0f             	mov    (%rdi),%rcx
    1fae:	48 c1 e6 05          	shl    $0x5,%rsi
    1fb2:	48 c1 e2 05          	shl    $0x5,%rdx
    1fb6:	c5 f8 10 04 31       	vmovups (%rcx,%rsi,1),%xmm0
    1fbb:	c5 f8 10 0c 11       	vmovups (%rcx,%rdx,1),%xmm1
    1fc0:	c5 f8 11 0c 31       	vmovups %xmm1,(%rcx,%rsi,1)
    1fc5:	c5 f8 11 04 11       	vmovups %xmm0,(%rcx,%rdx,1)
    1fca:	c5 f8 10 44 31 10    	vmovups 0x10(%rcx,%rsi,1),%xmm0
    1fd0:	c5 f8 10 4c 11 10    	vmovups 0x10(%rcx,%rdx,1),%xmm1
    1fd6:	c5 f8 11 4c 31 10    	vmovups %xmm1,0x10(%rcx,%rsi,1)
    1fdc:	c5 f8 11 44 11 10    	vmovups %xmm0,0x10(%rcx,%rdx,1)
    1fe2:	0f b6 c0             	movzbl %al,%eax
    1fe5:	c3                   	ret

Disassembly of section .fini:
