


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002090 <swap_ordered>:
    2090:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2094:	48 39 f0             	cmp    %rsi,%rax
    2097:	76 4b                	jbe    20e4 <swap_ordered+0x54>
    2099:	48 39 d0             	cmp    %rdx,%rax
    209c:	76 46                	jbe    20e4 <swap_ordered+0x54>
    209e:	48 39 d6             	cmp    %rdx,%rsi
    20a1:	74 41                	je     20e4 <swap_ordered+0x54>
    20a3:	48 8b 0f             	mov    (%rdi),%rcx
    20a6:	48 89 f7             	mov    %rsi,%rdi
    20a9:	49 89 d0             	mov    %rdx,%r8
    20ac:	48 c1 e7 05          	shl    $0x5,%rdi
    20b0:	49 c1 e0 05          	shl    $0x5,%r8
    20b4:	c5 f8 10 04 39       	vmovups (%rcx,%rdi,1),%xmm0
    20b9:	c4 a1 78 10 0c 01    	vmovups (%rcx,%r8,1),%xmm1
    20bf:	c5 f8 11 0c 39       	vmovups %xmm1,(%rcx,%rdi,1)
    20c4:	c4 a1 78 11 04 01    	vmovups %xmm0,(%rcx,%r8,1)
    20ca:	c5 f8 10 44 39 10    	vmovups 0x10(%rcx,%rdi,1),%xmm0
    20d0:	c4 a1 78 10 4c 01 10 	vmovups 0x10(%rcx,%r8,1),%xmm1
    20d7:	c5 f8 11 4c 39 10    	vmovups %xmm1,0x10(%rcx,%rdi,1)
    20dd:	c4 a1 78 11 44 01 10 	vmovups %xmm0,0x10(%rcx,%r8,1)
    20e4:	48 39 d0             	cmp    %rdx,%rax
    20e7:	0f 96 c1             	setbe  %cl
    20ea:	48 39 f0             	cmp    %rsi,%rax
    20ed:	0f 96 c0             	setbe  %al
    20f0:	08 c8                	or     %cl,%al
    20f2:	0f b6 c0             	movzbl %al,%eax
    20f5:	c3                   	ret

Disassembly of section .fini:
