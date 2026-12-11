0000000000000000 <rust_merge>:
   0:	55                   	push   %rbp
   1:	41 57                	push   %r15
   3:	41 56                	push   %r14
   5:	41 55                	push   %r13
   7:	41 54                	push   %r12
   9:	53                   	push   %rbx
   a:	48 83 ec 38          	sub    $0x38,%rsp
   e:	49 89 cc             	mov    %rcx,%r12
  11:	49 29 d4             	sub    %rdx,%r12
  14:	0f 84 8a 01 00 00    	je     1a4 <rust_merge+0x1a4>
  1a:	49 89 cf             	mov    %rcx,%r15
  1d:	49 39 c8             	cmp    %rcx,%r8
  20:	0f 84 7e 01 00 00    	je     1a4 <rust_merge+0x1a4>
  26:	49 89 d6             	mov    %rdx,%r14
  29:	4c 89 0c 24          	mov    %r9,(%rsp)
  2d:	48 8b 1e             	mov    (%rsi),%rbx
  30:	48 8b 4e 10          	mov    0x10(%rsi),%rcx
  34:	48 8b 6f 08          	mov    0x8(%rdi),%rbp
  38:	48 d1 ed             	shr    $1,%rbp
  3b:	48 39 e9             	cmp    %rbp,%rcx
  3e:	0f 82 71 01 00 00    	jb     1b5 <rust_merge+0x1b5>
  44:	4c 89 c5             	mov    %r8,%rbp
  47:	4c 29 fd             	sub    %r15,%rbp
  4a:	4c 8b 2f             	mov    (%rdi),%r13
  4d:	49 c1 e6 05          	shl    $0x5,%r14
  51:	4d 01 ee             	add    %r13,%r14
  54:	49 c1 e7 05          	shl    $0x5,%r15
  58:	4d 01 ef             	add    %r13,%r15
  5b:	49 39 ec             	cmp    %rbp,%r12
  5e:	0f 86 99 00 00 00    	jbe    fd <rust_merge+0xfd>
  64:	48 89 ea             	mov    %rbp,%rdx
  67:	48 c1 e2 05          	shl    $0x5,%rdx
  6b:	48 89 df             	mov    %rbx,%rdi
  6e:	4c 89 fe             	mov    %r15,%rsi
  71:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 77 <rust_merge+0x77>
			73: R_X86_64_GOTPCREL	memcpy-0x4
  77:	48 8b 04 24          	mov    (%rsp),%rax
  7b:	0f b6 00             	movzbl (%rax),%eax
  7e:	66 90                	xchg   %ax,%ax
  80:	48 8d 55 ff          	lea    -0x1(%rbp),%rdx
  84:	48 89 d1             	mov    %rdx,%rcx
  87:	48 c1 e1 05          	shl    $0x5,%rcx
  8b:	41 8b 77 e0          	mov    -0x20(%r15),%esi
  8f:	31 ff                	xor    %edi,%edi
  91:	45 31 c0             	xor    %r8d,%r8d
  94:	3b 34 0b             	cmp    (%rbx,%rcx,1),%esi
  97:	40 0f 92 c7          	setb   %dil
  9b:	41 0f 97 c0          	seta   %r8b
  9f:	84 c0                	test   %al,%al
  a1:	44 0f 45 c7          	cmovne %edi,%r8d
  a5:	45 84 c0             	test   %r8b,%r8b
  a8:	75 26                	jne    d0 <rust_merge+0xd0>
  aa:	48 8d 34 0b          	lea    (%rbx,%rcx,1),%rsi
  ae:	48 89 d5             	mov    %rdx,%rbp
  b1:	4c 89 ff             	mov    %r15,%rdi
  b4:	c5 fc 10 06          	vmovups (%rsi),%ymm0
  b8:	c4 c1 7c 11 04 0f    	vmovups %ymm0,(%r15,%rcx,1)
  be:	48 85 ed             	test   %rbp,%rbp
  c1:	75 23                	jne    e6 <rust_merge+0xe6>
  c3:	eb 29                	jmp    ee <rust_merge+0xee>
  c5:	66 66 2e 0f 1f 84 00 	data16 cs nopw 0x0(%rax,%rax,1)
  cc:	00 00 00 00 
  d0:	49 8d 77 e0          	lea    -0x20(%r15),%rsi
  d4:	48 89 f7             	mov    %rsi,%rdi
  d7:	c5 fc 10 06          	vmovups (%rsi),%ymm0
  db:	c4 c1 7c 11 04 0f    	vmovups %ymm0,(%r15,%rcx,1)
  e1:	48 85 ed             	test   %rbp,%rbp
  e4:	74 08                	je     ee <rust_merge+0xee>
  e6:	49 89 ff             	mov    %rdi,%r15
  e9:	4c 39 f7             	cmp    %r14,%rdi
  ec:	75 92                	jne    80 <rust_merge+0x80>
  ee:	48 c1 e5 05          	shl    $0x5,%rbp
  f2:	48 89 de             	mov    %rbx,%rsi
  f5:	48 89 ea             	mov    %rbp,%rdx
  f8:	e9 9e 00 00 00       	jmp    19b <rust_merge+0x19b>
  fd:	4c 89 e2             	mov    %r12,%rdx
 100:	48 c1 e2 05          	shl    $0x5,%rdx
 104:	48 89 df             	mov    %rbx,%rdi
 107:	4c 89 f6             	mov    %r14,%rsi
 10a:	4c 89 c5             	mov    %r8,%rbp
 10d:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 113 <rust_merge+0x113>
			10f: R_X86_64_GOTPCREL	memcpy-0x4
 113:	48 c1 e5 05          	shl    $0x5,%rbp
 117:	49 01 ed             	add    %rbp,%r13
 11a:	48 8b 04 24          	mov    (%rsp),%rax
 11e:	0f b6 00             	movzbl (%rax),%eax
 121:	66 66 66 66 66 66 2e 	data16 data16 data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
 128:	0f 1f 84 00 00 00 00 
 12f:	00 
 130:	8b 0b                	mov    (%rbx),%ecx
 132:	31 d2                	xor    %edx,%edx
 134:	31 f6                	xor    %esi,%esi
 136:	41 3b 0f             	cmp    (%r15),%ecx
 139:	0f 92 c2             	setb   %dl
 13c:	40 0f 97 c6          	seta   %sil
 140:	84 c0                	test   %al,%al
 142:	0f 45 f2             	cmovne %edx,%esi
 145:	40 84 f6             	test   %sil,%sil
 148:	74 26                	je     170 <rust_merge+0x170>
 14a:	c4 c1 7c 10 07       	vmovups (%r15),%ymm0
 14f:	c4 c1 7c 11 06       	vmovups %ymm0,(%r14)
 154:	49 83 c7 20          	add    $0x20,%r15
 158:	49 83 c6 20          	add    $0x20,%r14
 15c:	4d 85 e4             	test   %r12,%r12
 15f:	75 28                	jne    189 <rust_merge+0x189>
 161:	eb 2b                	jmp    18e <rust_merge+0x18e>
 163:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
 16a:	84 00 00 00 00 00 
 170:	c5 fc 10 03          	vmovups (%rbx),%ymm0
 174:	c4 c1 7c 11 06       	vmovups %ymm0,(%r14)
 179:	48 83 c3 20          	add    $0x20,%rbx
 17d:	49 ff cc             	dec    %r12
 180:	49 83 c6 20          	add    $0x20,%r14
 184:	4d 85 e4             	test   %r12,%r12
 187:	74 05                	je     18e <rust_merge+0x18e>
 189:	4d 39 ef             	cmp    %r13,%r15
 18c:	75 a2                	jne    130 <rust_merge+0x130>
 18e:	49 c1 e4 05          	shl    $0x5,%r12
 192:	4c 89 f7             	mov    %r14,%rdi
 195:	48 89 de             	mov    %rbx,%rsi
 198:	4c 89 e2             	mov    %r12,%rdx
 19b:	c5 f8 77             	vzeroupper
 19e:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 1a4 <rust_merge+0x1a4>
			1a0: R_X86_64_GOTPCREL	memcpy-0x4
 1a4:	31 c0                	xor    %eax,%eax
 1a6:	48 83 c4 38          	add    $0x38,%rsp
 1aa:	5b                   	pop    %rbx
 1ab:	41 5c                	pop    %r12
 1ad:	41 5d                	pop    %r13
 1af:	41 5e                	pop    %r14
 1b1:	41 5f                	pop    %r15
 1b3:	5d                   	pop    %rbp
 1b4:	c3                   	ret
 1b5:	48 89 7c 24 10       	mov    %rdi,0x10(%rsp)
 1ba:	4c 89 44 24 18       	mov    %r8,0x18(%rsp)
 1bf:	49 89 f5             	mov    %rsi,%r13
 1c2:	48 85 c9             	test   %rcx,%rcx
 1c5:	b8 08 00 00 00       	mov    $0x8,%eax
 1ca:	48 0f 44 d8          	cmove  %rax,%rbx
 1ce:	48 8d 7c 24 20       	lea    0x20(%rsp),%rdi
 1d3:	48 89 ce             	mov    %rcx,%rsi
 1d6:	48 89 da             	mov    %rbx,%rdx
 1d9:	48 89 4c 24 08       	mov    %rcx,0x8(%rsp)
 1de:	48 89 e9             	mov    %rbp,%rcx
 1e1:	e8 00 00 00 00       	call   1e6 <rust_merge+0x1e6>
			1e2: R_X86_64_PLT32	.text.unlikely._RNvMs4_NtCscdodAO9FK5_5alloc7raw_vecNtB5_11RawVecInner11finish_growCsayb12XgN5uP_5model-0x4
 1e6:	80 7c 24 20 00       	cmpb   $0x0,0x20(%rsp)
 1eb:	75 1c                	jne    209 <rust_merge+0x209>
 1ed:	48 8b 5c 24 28       	mov    0x28(%rsp),%rbx
 1f2:	49 89 5d 00          	mov    %rbx,0x0(%r13)
 1f6:	49 89 6d 10          	mov    %rbp,0x10(%r13)
 1fa:	4c 8b 44 24 18       	mov    0x18(%rsp),%r8
 1ff:	48 8b 7c 24 10       	mov    0x10(%rsp),%rdi
 204:	e9 3b fe ff ff       	jmp    44 <rust_merge+0x44>
 209:	4c 8b 74 24 08       	mov    0x8(%rsp),%r14
 20e:	48 8b 7c 24 28       	mov    0x28(%rsp),%rdi
 213:	48 8b 74 24 30       	mov    0x30(%rsp),%rsi
 218:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 21e <rust_merge+0x21e>
			21a: R_X86_64_GOTPCREL	_RNvNtCscdodAO9FK5_5alloc7raw_vec12handle_error-0x4
 21e:	0f 0b                	ud2
 220:	4c 89 f7             	mov    %r14,%rdi
 223:	48 89 de             	mov    %rbx,%rsi
 226:	e8 00 00 00 00       	call   22b <rust_merge+0x22b>
			227: R_X86_64_PLT32	.text._RINvNtCs4NRVxsYgnAr_4core3ptr9drop_glueINtNtCscdodAO9FK5_5alloc3vec3VecINtNtNtB4_3mem12maybe_uninit11MaybeUninitNtCsayb12XgN5uP_5model3RowEEEB1O_-0x4
 22b:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 231 <rust_merge+0x231>
			22d: R_X86_64_GOTPCREL	_RNvNtCs4NRVxsYgnAr_4core9panicking19panic_cannot_unwind-0x4

