Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

00000000000187c0 <rust_stripped>:
   187c0:	55                   	push   %rbp
   187c1:	41 57                	push   %r15
   187c3:	41 56                	push   %r14
   187c5:	41 55                	push   %r13
   187c7:	41 54                	push   %r12
   187c9:	53                   	push   %rbx
   187ca:	50                   	push   %rax
   187cb:	48 8b 1f             	mov    (%rdi),%rbx
   187ce:	48 8b 4f 08          	mov    0x8(%rdi),%rcx
   187d2:	45 31 f6             	xor    %r14d,%r14d
   187d5:	48 8d 04 0b          	lea    (%rbx,%rcx,1),%rax
   187d9:	48 85 c9             	test   %rcx,%rcx
   187dc:	0f 84 39 01 00 00    	je     1891b <rust_stripped+0x15b>
   187e2:	48 8d 15 16 cb 0a 00 	lea    0xacb16(%rip),%rdx        # c52ff <_RNvNtNtNtCs4NRVxsYgnAr_4core7unicode12unicode_data11white_space14WHITESPACE_MAP>
   187e9:	48 89 d9             	mov    %rbx,%rcx
   187ec:	eb 2b                	jmp    18819 <rust_stripped+0x59>
   187ee:	40 0f b6 ff          	movzbl %dil,%edi
   187f2:	0f b6 3c 3a          	movzbl (%rdx,%rdi,1),%edi
   187f6:	40 d0 ef             	shr    $1,%dil
   187f9:	40 f6 c7 01          	test   $0x1,%dil
   187fd:	0f 84 1e 01 00 00    	je     18921 <rust_stripped+0x161>
   18803:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
   1880a:	84 00 00 00 00 00
   18810:	48 39 c1             	cmp    %rax,%rcx
   18813:	0f 84 41 02 00 00    	je     18a5a <rust_stripped+0x29a>
   18819:	0f b6 39             	movzbl (%rcx),%edi
   1881c:	49 89 c8             	mov    %rcx,%r8
   1881f:	4d 89 f5             	mov    %r14,%r13
   18822:	40 84 ff             	test   %dil,%dil
   18825:	78 09                	js     18830 <rust_stripped+0x70>
   18827:	49 8d 48 01          	lea    0x1(%r8),%rcx
   1882b:	eb 73                	jmp    188a0 <rust_stripped+0xe0>
   1882d:	0f 1f 00             	nopl   (%rax)
   18830:	45 0f b6 58 01       	movzbl 0x1(%r8),%r11d
   18835:	41 89 f9             	mov    %edi,%r9d
   18838:	41 83 e1 1f          	and    $0x1f,%r9d
   1883c:	41 83 e3 3f          	and    $0x3f,%r11d
   18840:	40 80 ff df          	cmp    $0xdf,%dil
   18844:	76 36                	jbe    1887c <rust_stripped+0xbc>
   18846:	45 0f b6 50 02       	movzbl 0x2(%r8),%r10d
   1884b:	41 c1 e3 06          	shl    $0x6,%r11d
   1884f:	41 83 e2 3f          	and    $0x3f,%r10d
   18853:	45 09 da             	or     %r11d,%r10d
   18856:	40 80 ff f0          	cmp    $0xf0,%dil
   1885a:	72 30                	jb     1888c <rust_stripped+0xcc>
   1885c:	41 0f b6 78 03       	movzbl 0x3(%r8),%edi
   18861:	41 83 e1 07          	and    $0x7,%r9d
   18865:	41 c1 e2 06          	shl    $0x6,%r10d
   18869:	49 8d 48 04          	lea    0x4(%r8),%rcx
   1886d:	41 c1 e1 12          	shl    $0x12,%r9d
   18871:	83 e7 3f             	and    $0x3f,%edi
   18874:	44 09 d7             	or     %r10d,%edi
   18877:	44 09 cf             	or     %r9d,%edi
   1887a:	eb 24                	jmp    188a0 <rust_stripped+0xe0>
   1887c:	41 c1 e1 06          	shl    $0x6,%r9d
   18880:	49 8d 48 02          	lea    0x2(%r8),%rcx
   18884:	45 09 d9             	or     %r11d,%r9d
   18887:	44 89 cf             	mov    %r9d,%edi
   1888a:	eb 14                	jmp    188a0 <rust_stripped+0xe0>
   1888c:	41 c1 e1 0c          	shl    $0xc,%r9d
   18890:	49 8d 48 03          	lea    0x3(%r8),%rcx
   18894:	45 09 ca             	or     %r9d,%r10d
   18897:	44 89 d7             	mov    %r10d,%edi
   1889a:	66 0f 1f 44 00 00    	nopw   0x0(%rax,%rax,1)
   188a0:	49 89 ce             	mov    %rcx,%r14
   188a3:	4d 29 c6             	sub    %r8,%r14
   188a6:	44 8d 47 f7          	lea    -0x9(%rdi),%r8d
   188aa:	4d 01 ee             	add    %r13,%r14
   188ad:	41 83 f8 05          	cmp    $0x5,%r8d
   188b1:	0f 82 59 ff ff ff    	jb     18810 <rust_stripped+0x50>
   188b7:	83 ff 20             	cmp    $0x20,%edi
   188ba:	0f 84 50 ff ff ff    	je     18810 <rust_stripped+0x50>
   188c0:	81 ff 85 00 00 00    	cmp    $0x85,%edi
   188c6:	72 59                	jb     18921 <rust_stripped+0x161>
   188c8:	41 89 f8             	mov    %edi,%r8d
   188cb:	41 c1 e8 08          	shr    $0x8,%r8d
   188cf:	41 83 f8 1f          	cmp    $0x1f,%r8d
   188d3:	7f 1a                	jg     188ef <rust_stripped+0x12f>
   188d5:	45 85 c0             	test   %r8d,%r8d
   188d8:	74 34                	je     1890e <rust_stripped+0x14e>
   188da:	41 83 f8 16          	cmp    $0x16,%r8d
   188de:	75 41                	jne    18921 <rust_stripped+0x161>
   188e0:	81 ff 80 16 00 00    	cmp    $0x1680,%edi
   188e6:	40 0f 94 c7          	sete   %dil
   188ea:	e9 0a ff ff ff       	jmp    187f9 <rust_stripped+0x39>
   188ef:	41 83 f8 20          	cmp    $0x20,%r8d
   188f3:	0f 84 f5 fe ff ff    	je     187ee <rust_stripped+0x2e>
   188f9:	41 83 f8 30          	cmp    $0x30,%r8d
   188fd:	75 22                	jne    18921 <rust_stripped+0x161>
   188ff:	81 ff 00 30 00 00    	cmp    $0x3000,%edi
   18905:	40 0f 94 c7          	sete   %dil
   18909:	e9 eb fe ff ff       	jmp    187f9 <rust_stripped+0x39>
   1890e:	40 0f b6 ff          	movzbl %dil,%edi
   18912:	0f b6 3c 3a          	movzbl (%rdx,%rdi,1),%edi
   18916:	e9 de fe ff ff       	jmp    187f9 <rust_stripped+0x39>
   1891b:	48 89 d9             	mov    %rbx,%rcx
   1891e:	45 31 ed             	xor    %r13d,%r13d
   18921:	48 39 c1             	cmp    %rax,%rcx
   18924:	0f 84 2b 01 00 00    	je     18a55 <rust_stripped+0x295>
   1892a:	48 8d 15 ce c9 0a 00 	lea    0xac9ce(%rip),%rdx        # c52ff <_RNvNtNtNtCs4NRVxsYgnAr_4core7unicode12unicode_data11white_space14WHITESPACE_MAP>
   18931:	eb 26                	jmp    18959 <rust_stripped+0x199>
   18933:	45 0f b6 c0          	movzbl %r8b,%r8d
   18937:	46 0f b6 04 02       	movzbl (%rdx,%r8,1),%r8d
   1893c:	41 d0 e8             	shr    $1,%r8b
   1893f:	41 f6 c0 01          	test   $0x1,%r8b
   18943:	0f 84 06 01 00 00    	je     18a4f <rust_stripped+0x28f>
   18949:	0f 1f 80 00 00 00 00 	nopl   0x0(%rax)
   18950:	48 39 c1             	cmp    %rax,%rcx
   18953:	0f 84 fc 00 00 00    	je     18a55 <rust_stripped+0x295>
   18959:	44 0f be 40 ff       	movsbl -0x1(%rax),%r8d
   1895e:	48 89 c7             	mov    %rax,%rdi
   18961:	45 85 c0             	test   %r8d,%r8d
   18964:	78 1a                	js     18980 <rust_stripped+0x1c0>
   18966:	48 8d 47 ff          	lea    -0x1(%rdi),%rax
   1896a:	45 8d 48 f7          	lea    -0x9(%r8),%r9d
   1896e:	41 83 f9 05          	cmp    $0x5,%r9d
   18972:	72 dc                	jb     18950 <rust_stripped+0x190>
   18974:	eb 70                	jmp    189e6 <rust_stripped+0x226>
   18976:	66 2e 0f 1f 84 00 00 	cs nopw 0x0(%rax,%rax,1)
   1897d:	00 00 00
   18980:	44 0f b6 4f fe       	movzbl -0x2(%rdi),%r9d
   18985:	41 80 f9 c0          	cmp    $0xc0,%r9b
   18989:	7d 25                	jge    189b0 <rust_stripped+0x1f0>
   1898b:	44 0f b6 57 fd       	movzbl -0x3(%rdi),%r10d
   18990:	41 80 fa c0          	cmp    $0xc0,%r10b
   18994:	7d 24                	jge    189ba <rust_stripped+0x1fa>
   18996:	44 0f b6 5f fc       	movzbl -0x4(%rdi),%r11d
   1899b:	41 83 e2 3f          	and    $0x3f,%r10d
   1899f:	48 8d 47 fc          	lea    -0x4(%rdi),%rax
   189a3:	41 83 e3 07          	and    $0x7,%r11d
   189a7:	41 c1 e3 06          	shl    $0x6,%r11d
   189ab:	45 09 da             	or     %r11d,%r10d
   189ae:	eb 12                	jmp    189c2 <rust_stripped+0x202>
   189b0:	48 8d 47 fe          	lea    -0x2(%rdi),%rax
   189b4:	41 83 e1 1f          	and    $0x1f,%r9d
   189b8:	eb 13                	jmp    189cd <rust_stripped+0x20d>
   189ba:	48 8d 47 fd          	lea    -0x3(%rdi),%rax
   189be:	41 83 e2 0f          	and    $0xf,%r10d
   189c2:	41 c1 e2 06          	shl    $0x6,%r10d
   189c6:	41 83 e1 3f          	and    $0x3f,%r9d
   189ca:	45 09 d1             	or     %r10d,%r9d
   189cd:	41 c1 e1 06          	shl    $0x6,%r9d
   189d1:	41 83 e0 3f          	and    $0x3f,%r8d
   189d5:	45 09 c8             	or     %r9d,%r8d
   189d8:	45 8d 48 f7          	lea    -0x9(%r8),%r9d
   189dc:	41 83 f9 05          	cmp    $0x5,%r9d
   189e0:	0f 82 6a ff ff ff    	jb     18950 <rust_stripped+0x190>
   189e6:	41 83 f8 20          	cmp    $0x20,%r8d
   189ea:	0f 84 60 ff ff ff    	je     18950 <rust_stripped+0x190>
   189f0:	41 81 f8 85 00 00 00 	cmp    $0x85,%r8d
   189f7:	72 56                	jb     18a4f <rust_stripped+0x28f>
   189f9:	45 89 c1             	mov    %r8d,%r9d
   189fc:	41 c1 e9 08          	shr    $0x8,%r9d
   18a00:	41 83 f9 1f          	cmp    $0x1f,%r9d
   18a04:	7f 1b                	jg     18a21 <rust_stripped+0x261>
   18a06:	45 85 c9             	test   %r9d,%r9d
   18a09:	74 36                	je     18a41 <rust_stripped+0x281>
   18a0b:	41 83 f9 16          	cmp    $0x16,%r9d
   18a0f:	75 3e                	jne    18a4f <rust_stripped+0x28f>
   18a11:	41 81 f8 80 16 00 00 	cmp    $0x1680,%r8d
   18a18:	41 0f 94 c0          	sete   %r8b
   18a1c:	e9 1e ff ff ff       	jmp    1893f <rust_stripped+0x17f>
   18a21:	41 83 f9 20          	cmp    $0x20,%r9d
   18a25:	0f 84 08 ff ff ff    	je     18933 <rust_stripped+0x173>
   18a2b:	41 83 f9 30          	cmp    $0x30,%r9d
   18a2f:	75 1e                	jne    18a4f <rust_stripped+0x28f>
   18a31:	41 81 f8 00 30 00 00 	cmp    $0x3000,%r8d
   18a38:	41 0f 94 c0          	sete   %r8b
   18a3c:	e9 fe fe ff ff       	jmp    1893f <rust_stripped+0x17f>
   18a41:	45 0f b6 c0          	movzbl %r8b,%r8d
   18a45:	46 0f b6 04 02       	movzbl (%rdx,%r8,1),%r8d
   18a4a:	e9 f0 fe ff ff       	jmp    1893f <rust_stripped+0x17f>
   18a4f:	49 29 ce             	sub    %rcx,%r14
   18a52:	49 01 fe             	add    %rdi,%r14
   18a55:	4d 29 ee             	sub    %r13,%r14
   18a58:	75 12                	jne    18a6c <rust_stripped+0x2ac>
   18a5a:	c5 f8 57 c0          	vxorps %xmm0,%xmm0,%xmm0
   18a5e:	c5 f8 11 06          	vmovups %xmm0,(%rsi)
   18a62:	48 c7 46 10 00 00 00 	movq   $0x0,0x10(%rsi)
   18a69:	00
   18a6a:	eb 3b                	jmp    18aa7 <rust_stripped+0x2e7>
   18a6c:	4d 8d 7e 01          	lea    0x1(%r14),%r15
   18a70:	48 89 f5             	mov    %rsi,%rbp
   18a73:	4c 89 ff             	mov    %r15,%rdi
   18a76:	ff 15 bc 55 0d 00    	call   *0xd55bc(%rip)        # ee038 <_DYNAMIC+0x320>
   18a7c:	48 85 c0             	test   %rax,%rax
   18a7f:	74 37                	je     18ab8 <rust_stripped+0x2f8>
   18a81:	4c 01 eb             	add    %r13,%rbx
   18a84:	49 89 c4             	mov    %rax,%r12
   18a87:	48 89 c7             	mov    %rax,%rdi
   18a8a:	4c 89 f2             	mov    %r14,%rdx
   18a8d:	48 89 de             	mov    %rbx,%rsi
   18a90:	ff 15 0a 64 0d 00    	call   *0xd640a(%rip)        # eeea0 <memcpy@GLIBC_2.14>
   18a96:	4c 89 65 00          	mov    %r12,0x0(%rbp)
   18a9a:	4c 89 75 08          	mov    %r14,0x8(%rbp)
   18a9e:	43 c6 04 34 00       	movb   $0x0,(%r12,%r14,1)
   18aa3:	4c 89 7d 10          	mov    %r15,0x10(%rbp)
   18aa7:	31 c0                	xor    %eax,%eax
   18aa9:	48 83 c4 08          	add    $0x8,%rsp
   18aad:	5b                   	pop    %rbx
   18aae:	41 5c                	pop    %r12
   18ab0:	41 5d                	pop    %r13
   18ab2:	41 5e                	pop    %r14
   18ab4:	41 5f                	pop    %r15
   18ab6:	5d                   	pop    %rbp
   18ab7:	c3                   	ret
   18ab8:	ff 15 42 64 0d 00    	call   *0xd6442(%rip)        # eef00 <_DYNAMIC+0x11e8>
   18abe:	0f 0b                	ud2
   18ac0:	ff 15 2a 58 0d 00    	call   *0xd582a(%rip)        # ee2f0 <_DYNAMIC+0x5d8>

Disassembly of section .fini:
