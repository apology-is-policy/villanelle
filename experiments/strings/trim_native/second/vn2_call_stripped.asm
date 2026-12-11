Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000018540 <vn2_call_stripped>:
   18540:	55                   	push   %rbp
   18541:	41 57                	push   %r15
   18543:	41 56                	push   %r14
   18545:	41 55                	push   %r13
   18547:	41 54                	push   %r12
   18549:	53                   	push   %rbx
   1854a:	50                   	push   %rax
   1854b:	48 8b 47 08          	mov    0x8(%rdi),%rax
   1854f:	48 85 c0             	test   %rax,%rax
   18552:	0f 84 40 02 00 00    	je     18798 <vn2_call_stripped+0x258>
   18558:	48 8b 0f             	mov    (%rdi),%rcx
   1855b:	bf 83 00 00 00       	mov    $0x83,%edi
   18560:	45 31 f6             	xor    %r14d,%r14d
   18563:	31 d2                	xor    %edx,%edx
   18565:	eb 29                	jmp    18590 <vn2_call_stripped+0x50>
   18567:	66 0f 1f 84 00 00 00 	nopw   0x0(%rax,%rax,1)
   1856e:	00 00
   18570:	41 b8 01 00 00 00    	mov    $0x1,%r8d
   18576:	45 8d 4a f7          	lea    -0x9(%r10),%r9d
   1857a:	41 83 f9 05          	cmp    $0x5,%r9d
   1857e:	0f 83 ab 00 00 00    	jae    1862f <vn2_call_stripped+0xef>
   18584:	4c 01 c2             	add    %r8,%rdx
   18587:	48 39 c2             	cmp    %rax,%rdx
   1858a:	0f 84 0b 02 00 00    	je     1879b <vn2_call_stripped+0x25b>
   18590:	44 0f b6 14 11       	movzbl (%rcx,%rdx,1),%r10d
   18595:	48 8d 1c 11          	lea    (%rcx,%rdx,1),%rbx
   18599:	45 84 d2             	test   %r10b,%r10b
   1859c:	79 d2                	jns    18570 <vn2_call_stripped+0x30>
   1859e:	49 89 c3             	mov    %rax,%r11
   185a1:	49 29 d3             	sub    %rdx,%r11
   185a4:	49 83 fb 01          	cmp    $0x1,%r11
   185a8:	0f 86 da 00 00 00    	jbe    18688 <vn2_call_stripped+0x148>
   185ae:	44 0f b6 4b 01       	movzbl 0x1(%rbx),%r9d
   185b3:	41 81 f9 a0 00 00 00 	cmp    $0xa0,%r9d
   185ba:	41 0f 94 c0          	sete   %r8b
   185be:	41 81 f9 85 00 00 00 	cmp    $0x85,%r9d
   185c5:	40 0f 94 c5          	sete   %bpl
   185c9:	41 81 fa c2 00 00 00 	cmp    $0xc2,%r10d
   185d0:	75 0b                	jne    185dd <vn2_call_stripped+0x9d>
   185d2:	44 08 c5             	or     %r8b,%bpl
   185d5:	41 b8 02 00 00 00    	mov    $0x2,%r8d
   185db:	75 a7                	jne    18584 <vn2_call_stripped+0x44>
   185dd:	49 83 fb 02          	cmp    $0x2,%r11
   185e1:	0f 84 a1 00 00 00    	je     18688 <vn2_call_stripped+0x148>
   185e7:	44 0f b6 43 02       	movzbl 0x2(%rbx),%r8d
   185ec:	41 c1 e2 10          	shl    $0x10,%r10d
   185f0:	41 c1 e1 08          	shl    $0x8,%r9d
   185f4:	45 09 d1             	or     %r10d,%r9d
   185f7:	45 09 c1             	or     %r8d,%r9d
   185fa:	41 b8 03 00 00 00    	mov    $0x3,%r8d
   18600:	41 81 f9 9e 81 e2 00 	cmp    $0xe2819e,%r9d
   18607:	7f 32                	jg     1863b <vn2_call_stripped+0xfb>
   18609:	45 8d 91 58 7f 1d ff 	lea    -0xe280a8(%r9),%r10d
   18610:	41 83 fa 07          	cmp    $0x7,%r10d
   18614:	77 0a                	ja     18620 <vn2_call_stripped+0xe0>
   18616:	44 0f a3 d7          	bt     %r10d,%edi
   1861a:	0f 82 64 ff ff ff    	jb     18584 <vn2_call_stripped+0x44>
   18620:	41 81 f9 80 9a e1 00 	cmp    $0xe19a80,%r9d
   18627:	0f 84 57 ff ff ff    	je     18584 <vn2_call_stripped+0x44>
   1862d:	eb 26                	jmp    18655 <vn2_call_stripped+0x115>
   1862f:	41 83 fa 20          	cmp    $0x20,%r10d
   18633:	0f 84 4b ff ff ff    	je     18584 <vn2_call_stripped+0x44>
   18639:	eb 4d                	jmp    18688 <vn2_call_stripped+0x148>
   1863b:	41 81 f9 9f 81 e2 00 	cmp    $0xe2819f,%r9d
   18642:	0f 84 3c ff ff ff    	je     18584 <vn2_call_stripped+0x44>
   18648:	41 81 f9 80 80 e3 00 	cmp    $0xe38080,%r9d
   1864f:	0f 84 2f ff ff ff    	je     18584 <vn2_call_stripped+0x44>
   18655:	41 81 c1 80 7f 1d ff 	add    $0xff1d7f80,%r9d
   1865c:	41 83 f9 0b          	cmp    $0xb,%r9d
   18660:	0f 82 1e ff ff ff    	jb     18584 <vn2_call_stripped+0x44>
   18666:	eb 20                	jmp    18688 <vn2_call_stripped+0x148>
   18668:	0f 1f 84 00 00 00 00 	nopl   0x0(%rax,%rax,1)
   1866f:	00
   18670:	48 c7 c7 ff ff ff ff 	mov    $0xffffffffffffffff,%rdi
   18677:	45 8d 48 f7          	lea    -0x9(%r8),%r9d
   1867b:	41 83 f9 05          	cmp    $0x5,%r9d
   1867f:	0f 83 a8 00 00 00    	jae    1872d <vn2_call_stripped+0x1ed>
   18685:	48 01 f8             	add    %rdi,%rax
   18688:	44 0f b6 44 01 ff    	movzbl -0x1(%rcx,%rax,1),%r8d
   1868e:	49 89 c7             	mov    %rax,%r15
   18691:	49 29 d7             	sub    %rdx,%r15
   18694:	45 84 c0             	test   %r8b,%r8b
   18697:	79 d7                	jns    18670 <vn2_call_stripped+0x130>
   18699:	49 83 ff 02          	cmp    $0x2,%r15
   1869d:	0f 82 c1 00 00 00    	jb     18764 <vn2_call_stripped+0x224>
   186a3:	44 0f b6 4c 01 fe    	movzbl -0x2(%rcx,%rax,1),%r9d
   186a9:	41 81 f8 85 00 00 00 	cmp    $0x85,%r8d
   186b0:	40 0f 95 c7          	setne  %dil
   186b4:	41 81 f8 a0 00 00 00 	cmp    $0xa0,%r8d
   186bb:	41 0f 95 c2          	setne  %r10b
   186bf:	44 84 d7             	test   %r10b,%dil
   186c2:	75 0d                	jne    186d1 <vn2_call_stripped+0x191>
   186c4:	48 c7 c7 fe ff ff ff 	mov    $0xfffffffffffffffe,%rdi
   186cb:	41 80 f9 c2          	cmp    $0xc2,%r9b
   186cf:	74 b4                	je     18685 <vn2_call_stripped+0x145>
   186d1:	49 83 ff 02          	cmp    $0x2,%r15
   186d5:	0f 84 89 00 00 00    	je     18764 <vn2_call_stripped+0x224>
   186db:	0f b6 7c 01 fd       	movzbl -0x3(%rcx,%rax,1),%edi
   186e0:	45 0f b6 c9          	movzbl %r9b,%r9d
   186e4:	41 c1 e1 08          	shl    $0x8,%r9d
   186e8:	45 09 c1             	or     %r8d,%r9d
   186eb:	c1 e7 10             	shl    $0x10,%edi
   186ee:	41 09 f9             	or     %edi,%r9d
   186f1:	48 c7 c7 fd ff ff ff 	mov    $0xfffffffffffffffd,%rdi
   186f8:	41 81 f9 9e 81 e2 00 	cmp    $0xe2819e,%r9d
   186ff:	7f 38                	jg     18739 <vn2_call_stripped+0x1f9>
   18701:	45 8d 81 58 7f 1d ff 	lea    -0xe280a8(%r9),%r8d
   18708:	41 83 f8 07          	cmp    $0x7,%r8d
   1870c:	77 10                	ja     1871e <vn2_call_stripped+0x1de>
   1870e:	41 ba 83 00 00 00    	mov    $0x83,%r10d
   18714:	45 0f a3 c2          	bt     %r8d,%r10d
   18718:	0f 82 67 ff ff ff    	jb     18685 <vn2_call_stripped+0x145>
   1871e:	41 81 f9 80 9a e1 00 	cmp    $0xe19a80,%r9d
   18725:	0f 84 5a ff ff ff    	je     18685 <vn2_call_stripped+0x145>
   1872b:	eb 26                	jmp    18753 <vn2_call_stripped+0x213>
   1872d:	41 83 f8 20          	cmp    $0x20,%r8d
   18731:	0f 84 4e ff ff ff    	je     18685 <vn2_call_stripped+0x145>
   18737:	eb 2b                	jmp    18764 <vn2_call_stripped+0x224>
   18739:	41 81 f9 9f 81 e2 00 	cmp    $0xe2819f,%r9d
   18740:	0f 84 3f ff ff ff    	je     18685 <vn2_call_stripped+0x145>
   18746:	41 81 f9 80 80 e3 00 	cmp    $0xe38080,%r9d
   1874d:	0f 84 32 ff ff ff    	je     18685 <vn2_call_stripped+0x145>
   18753:	41 81 c1 80 7f 1d ff 	add    $0xff1d7f80,%r9d
   1875a:	41 83 f9 0b          	cmp    $0xb,%r9d
   1875e:	0f 82 21 ff ff ff    	jb     18685 <vn2_call_stripped+0x145>
   18764:	49 8d 7f 01          	lea    0x1(%r15),%rdi
   18768:	49 89 f5             	mov    %rsi,%r13
   1876b:	e8 e0 c5 ff ff       	call   14d50 <__wrap_malloc>
   18770:	4d 89 fc             	mov    %r15,%r12
   18773:	49 ff c4             	inc    %r12
   18776:	49 89 c6             	mov    %rax,%r14
   18779:	74 05                	je     18780 <vn2_call_stripped+0x240>
   1877b:	4d 85 f6             	test   %r14,%r14
   1877e:	74 3d                	je     187bd <vn2_call_stripped+0x27d>
   18780:	4c 89 f7             	mov    %r14,%rdi
   18783:	48 89 de             	mov    %rbx,%rsi
   18786:	4c 89 fa             	mov    %r15,%rdx
   18789:	e8 52 59 ff ff       	call   e0e0 <memcpy@plt>
   1878e:	4c 89 ee             	mov    %r13,%rsi
   18791:	43 c6 04 3e 00       	movb   $0x0,(%r14,%r15,1)
   18796:	eb 09                	jmp    187a1 <vn2_call_stripped+0x261>
   18798:	45 31 f6             	xor    %r14d,%r14d
   1879b:	45 31 ff             	xor    %r15d,%r15d
   1879e:	45 31 e4             	xor    %r12d,%r12d
   187a1:	4c 89 36             	mov    %r14,(%rsi)
   187a4:	4c 89 7e 08          	mov    %r15,0x8(%rsi)
   187a8:	4c 89 66 10          	mov    %r12,0x10(%rsi)
   187ac:	31 c0                	xor    %eax,%eax
   187ae:	48 83 c4 08          	add    $0x8,%rsp
   187b2:	5b                   	pop    %rbx
   187b3:	41 5c                	pop    %r12
   187b5:	41 5d                	pop    %r13
   187b7:	41 5e                	pop    %r14
   187b9:	41 5f                	pop    %r15
   187bb:	5d                   	pop    %rbp
   187bc:	c3                   	ret
   187bd:	0f 0b                	ud2

Disassembly of section .fini:
