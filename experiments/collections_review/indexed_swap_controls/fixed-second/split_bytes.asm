


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001e80 <swap_split_bytes>:
    1e80:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1e84:	48 39 f0             	cmp    %rsi,%rax
    1e87:	0f 96 c1             	setbe  %cl
    1e8a:	48 39 d0             	cmp    %rdx,%rax
    1e8d:	0f 96 c0             	setbe  %al
    1e90:	08 c8                	or     %cl,%al
    1e92:	48 39 d6             	cmp    %rdx,%rsi
    1e95:	74 2f                	je     1ec6 <swap_split_bytes+0x46>
    1e97:	84 c0                	test   %al,%al
    1e99:	75 2b                	jne    1ec6 <swap_split_bytes+0x46>
    1e9b:	48 8b 0f             	mov    (%rdi),%rcx
    1e9e:	48 c1 e6 05          	shl    $0x5,%rsi
    1ea2:	48 c1 e2 05          	shl    $0x5,%rdx
    1ea6:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    1eab:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    1eb1:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    1eb6:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    1ebb:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    1ec1:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    1ec6:	0f b6 c0             	movzbl %al,%eax
    1ec9:	c5 f8 77             	vzeroupper
    1ecc:	c3                   	ret

Disassembly of section .fini:
