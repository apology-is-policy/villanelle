Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000016000 <vn2_call_stripped>:
   16000:	55                   	push   %rbp
   16001:	41 57                	push   %r15
   16003:	41 56                	push   %r14
   16005:	41 55                	push   %r13
   16007:	41 54                	push   %r12
   16009:	53                   	push   %rbx
   1600a:	50                   	push   %rax
   1600b:	48 8b 47 08          	mov    0x8(%rdi),%rax
   1600f:	48 85 c0             	test   %rax,%rax
   16012:	0f 84 40 02 00 00    	je     16258 <vn2_call_stripped+0x258>
   16018:	48 8b 0f             	mov    (%rdi),%rcx
   1601b:	45 31 f6             	xor    %r14d,%r14d
   1601e:	bf 83 00 00 00       	mov    $0x83,%edi
   16023:	31 d2                	xor    %edx,%edx
   16025:	eb 29                	jmp    16050 <vn2_call_stripped+0x50>
   16027:	66 0f 1f 84 00 00 00 	nopw   0x0(%rax,%rax,1)
   1602e:	00 00
   16030:	41 b8 01 00 00 00    	mov    $0x1,%r8d
   16036:	45 8d 4a f7          	lea    -0x9(%r10),%r9d
   1603a:	41 83 f9 05          	cmp    $0x5,%r9d
   1603e:	0f 83 ab 00 00 00    	jae    160ef <vn2_call_stripped+0xef>
   16044:	4c 01 c2             	add    %r8,%rdx
   16047:	48 39 c2             	cmp    %rax,%rdx
   1604a:	0f 84 0b 02 00 00    	je     1625b <vn2_call_stripped+0x25b>
   16050:	48 8d 1c 11          	lea    (%rcx,%rdx,1),%rbx
   16054:	44 0f b6 14 11       	movzbl (%rcx,%rdx,1),%r10d
   16059:	45 84 d2             	test   %r10b,%r10b
   1605c:	79 d2                	jns    16030 <vn2_call_stripped+0x30>
   1605e:	49 89 c3             	mov    %rax,%r11
   16061:	49 29 d3             	sub    %rdx,%r11
   16064:	49 83 fb 01          	cmp    $0x1,%r11
   16068:	0f 86 da 00 00 00    	jbe    16148 <vn2_call_stripped+0x148>
   1606e:	44 0f b6 4b 01       	movzbl 0x1(%rbx),%r9d
   16073:	41 81 f9 a0 00 00 00 	cmp    $0xa0,%r9d
   1607a:	41 0f 94 c0          	sete   %r8b
   1607e:	41 81 f9 85 00 00 00 	cmp    $0x85,%r9d
   16085:	40 0f 94 c5          	sete   %bpl
   16089:	41 81 fa c2 00 00 00 	cmp    $0xc2,%r10d
   16090:	75 0b                	jne    1609d <vn2_call_stripped+0x9d>
   16092:	44 08 c5             	or     %r8b,%bpl
   16095:	41 b8 02 00 00 00    	mov    $0x2,%r8d
   1609b:	75 a7                	jne    16044 <vn2_call_stripped+0x44>
   1609d:	49 83 fb 02          	cmp    $0x2,%r11
   160a1:	0f 84 a1 00 00 00    	je     16148 <vn2_call_stripped+0x148>
   160a7:	44 0f b6 43 02       	movzbl 0x2(%rbx),%r8d
   160ac:	41 c1 e2 10          	shl    $0x10,%r10d
   160b0:	41 c1 e1 08          	shl    $0x8,%r9d
   160b4:	45 09 d1             	or     %r10d,%r9d
   160b7:	45 09 c1             	or     %r8d,%r9d
   160ba:	41 b8 03 00 00 00    	mov    $0x3,%r8d
   160c0:	41 81 f9 9e 81 e2 00 	cmp    $0xe2819e,%r9d
   160c7:	7f 32                	jg     160fb <vn2_call_stripped+0xfb>
   160c9:	45 8d 91 58 7f 1d ff 	lea    -0xe280a8(%r9),%r10d
   160d0:	41 83 fa 07          	cmp    $0x7,%r10d
   160d4:	77 0a                	ja     160e0 <vn2_call_stripped+0xe0>
   160d6:	44 0f a3 d7          	bt     %r10d,%edi
   160da:	0f 82 64 ff ff ff    	jb     16044 <vn2_call_stripped+0x44>
   160e0:	41 81 f9 80 9a e1 00 	cmp    $0xe19a80,%r9d
   160e7:	0f 84 57 ff ff ff    	je     16044 <vn2_call_stripped+0x44>
   160ed:	eb 26                	jmp    16115 <vn2_call_stripped+0x115>
   160ef:	41 83 fa 20          	cmp    $0x20,%r10d
   160f3:	0f 84 4b ff ff ff    	je     16044 <vn2_call_stripped+0x44>
   160f9:	eb 4d                	jmp    16148 <vn2_call_stripped+0x148>
   160fb:	41 81 f9 9f 81 e2 00 	cmp    $0xe2819f,%r9d
   16102:	0f 84 3c ff ff ff    	je     16044 <vn2_call_stripped+0x44>
   16108:	41 81 f9 80 80 e3 00 	cmp    $0xe38080,%r9d
   1610f:	0f 84 2f ff ff ff    	je     16044 <vn2_call_stripped+0x44>
   16115:	41 81 c1 80 7f 1d ff 	add    $0xff1d7f80,%r9d
   1611c:	41 83 f9 0b          	cmp    $0xb,%r9d
   16120:	0f 82 1e ff ff ff    	jb     16044 <vn2_call_stripped+0x44>
   16126:	eb 20                	jmp    16148 <vn2_call_stripped+0x148>
   16128:	0f 1f 84 00 00 00 00 	nopl   0x0(%rax,%rax,1)
   1612f:	00
   16130:	48 c7 c7 ff ff ff ff 	mov    $0xffffffffffffffff,%rdi
   16137:	45 8d 48 f7          	lea    -0x9(%r8),%r9d
   1613b:	41 83 f9 05          	cmp    $0x5,%r9d
   1613f:	0f 83 a8 00 00 00    	jae    161ed <vn2_call_stripped+0x1ed>
   16145:	48 01 f8             	add    %rdi,%rax
   16148:	49 89 c7             	mov    %rax,%r15
   1614b:	49 29 d7             	sub    %rdx,%r15
   1614e:	44 0f b6 44 01 ff    	movzbl -0x1(%rcx,%rax,1),%r8d
   16154:	45 84 c0             	test   %r8b,%r8b
   16157:	79 d7                	jns    16130 <vn2_call_stripped+0x130>
   16159:	49 83 ff 02          	cmp    $0x2,%r15
   1615d:	0f 82 c1 00 00 00    	jb     16224 <vn2_call_stripped+0x224>
   16163:	44 0f b6 4c 01 fe    	movzbl -0x2(%rcx,%rax,1),%r9d
   16169:	41 81 f8 85 00 00 00 	cmp    $0x85,%r8d
   16170:	40 0f 95 c7          	setne  %dil
   16174:	41 81 f8 a0 00 00 00 	cmp    $0xa0,%r8d
   1617b:	41 0f 95 c2          	setne  %r10b
   1617f:	44 84 d7             	test   %r10b,%dil
   16182:	75 0d                	jne    16191 <vn2_call_stripped+0x191>
   16184:	48 c7 c7 fe ff ff ff 	mov    $0xfffffffffffffffe,%rdi
   1618b:	41 80 f9 c2          	cmp    $0xc2,%r9b
   1618f:	74 b4                	je     16145 <vn2_call_stripped+0x145>
   16191:	49 83 ff 02          	cmp    $0x2,%r15
   16195:	0f 84 89 00 00 00    	je     16224 <vn2_call_stripped+0x224>
   1619b:	45 0f b6 c9          	movzbl %r9b,%r9d
   1619f:	0f b6 7c 01 fd       	movzbl -0x3(%rcx,%rax,1),%edi
   161a4:	c1 e7 10             	shl    $0x10,%edi
   161a7:	41 c1 e1 08          	shl    $0x8,%r9d
   161ab:	45 09 c1             	or     %r8d,%r9d
   161ae:	41 09 f9             	or     %edi,%r9d
   161b1:	48 c7 c7 fd ff ff ff 	mov    $0xfffffffffffffffd,%rdi
   161b8:	41 81 f9 9e 81 e2 00 	cmp    $0xe2819e,%r9d
   161bf:	7f 38                	jg     161f9 <vn2_call_stripped+0x1f9>
   161c1:	45 8d 81 58 7f 1d ff 	lea    -0xe280a8(%r9),%r8d
   161c8:	41 83 f8 07          	cmp    $0x7,%r8d
   161cc:	77 10                	ja     161de <vn2_call_stripped+0x1de>
   161ce:	41 ba 83 00 00 00    	mov    $0x83,%r10d
   161d4:	45 0f a3 c2          	bt     %r8d,%r10d
   161d8:	0f 82 67 ff ff ff    	jb     16145 <vn2_call_stripped+0x145>
   161de:	41 81 f9 80 9a e1 00 	cmp    $0xe19a80,%r9d
   161e5:	0f 84 5a ff ff ff    	je     16145 <vn2_call_stripped+0x145>
   161eb:	eb 26                	jmp    16213 <vn2_call_stripped+0x213>
   161ed:	41 83 f8 20          	cmp    $0x20,%r8d
   161f1:	0f 84 4e ff ff ff    	je     16145 <vn2_call_stripped+0x145>
   161f7:	eb 2b                	jmp    16224 <vn2_call_stripped+0x224>
   161f9:	41 81 f9 9f 81 e2 00 	cmp    $0xe2819f,%r9d
   16200:	0f 84 3f ff ff ff    	je     16145 <vn2_call_stripped+0x145>
   16206:	41 81 f9 80 80 e3 00 	cmp    $0xe38080,%r9d
   1620d:	0f 84 32 ff ff ff    	je     16145 <vn2_call_stripped+0x145>
   16213:	41 81 c1 80 7f 1d ff 	add    $0xff1d7f80,%r9d
   1621a:	41 83 f9 0b          	cmp    $0xb,%r9d
   1621e:	0f 82 21 ff ff ff    	jb     16145 <vn2_call_stripped+0x145>
   16224:	49 89 f5             	mov    %rsi,%r13
   16227:	49 8d 7f 01          	lea    0x1(%r15),%rdi
   1622b:	e8 20 eb ff ff       	call   14d50 <__wrap_malloc>
   16230:	49 89 c6             	mov    %rax,%r14
   16233:	4d 89 fc             	mov    %r15,%r12
   16236:	49 ff c4             	inc    %r12
   16239:	74 05                	je     16240 <vn2_call_stripped+0x240>
   1623b:	4d 85 f6             	test   %r14,%r14
   1623e:	74 3d                	je     1627d <vn2_call_stripped+0x27d>
   16240:	4c 89 f7             	mov    %r14,%rdi
   16243:	48 89 de             	mov    %rbx,%rsi
   16246:	4c 89 fa             	mov    %r15,%rdx
   16249:	e8 92 7e ff ff       	call   e0e0 <memcpy@plt>
   1624e:	43 c6 04 3e 00       	movb   $0x0,(%r14,%r15,1)
   16253:	4c 89 ee             	mov    %r13,%rsi
   16256:	eb 09                	jmp    16261 <vn2_call_stripped+0x261>
   16258:	45 31 f6             	xor    %r14d,%r14d
   1625b:	45 31 ff             	xor    %r15d,%r15d
   1625e:	45 31 e4             	xor    %r12d,%r12d
   16261:	4c 89 36             	mov    %r14,(%rsi)
   16264:	4c 89 7e 08          	mov    %r15,0x8(%rsi)
   16268:	4c 89 66 10          	mov    %r12,0x10(%rsi)
   1626c:	31 c0                	xor    %eax,%eax
   1626e:	48 83 c4 08          	add    $0x8,%rsp
   16272:	5b                   	pop    %rbx
   16273:	41 5c                	pop    %r12
   16275:	41 5d                	pop    %r13
   16277:	41 5e                	pop    %r14
   16279:	41 5f                	pop    %r15
   1627b:	5d                   	pop    %rbp
   1627c:	c3                   	ret
   1627d:	0f 0b                	ud2

Disassembly of section .fini:
