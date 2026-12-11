


Disassembly of section .text:

0000000000000000 <vn2_call_exchange>:
   0:	48 8b 47 08          	mov    0x8(%rdi),%rax
   4:	48 39 f0             	cmp    %rsi,%rax
   7:	0f 96 c1             	setbe  %cl
   a:	48 39 d0             	cmp    %rdx,%rax
   d:	0f 96 c0             	setbe  %al
  10:	08 c8                	or     %cl,%al
  12:	48 39 d6             	cmp    %rdx,%rsi
  15:	74 1b                	je     32 <vn2_call_exchange+0x32>
  17:	84 c0                	test   %al,%al
  19:	75 17                	jne    32 <vn2_call_exchange+0x32>
  1b:	48 8b 07             	mov    (%rdi),%rax
  1e:	c5 fb 10 04 f0       	vmovsd (%rax,%rsi,8),%xmm0
  23:	48 8b 0c d0          	mov    (%rax,%rdx,8),%rcx
  27:	48 89 0c f0          	mov    %rcx,(%rax,%rsi,8)
  2b:	c5 fb 11 04 d0       	vmovsd %xmm0,(%rax,%rdx,8)
  30:	31 c0                	xor    %eax,%eax
  32:	0f b6 c0             	movzbl %al,%eax
  35:	c3                   	ret
