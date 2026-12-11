
model.o:     file format elf64-x86-64


Disassembly of section .text.rust_prepare:

0000000000000000 <rust_prepare>:
   0:	55                   	push   %rbp
   1:	41 57                	push   %r15
   3:	41 56                	push   %r14
   5:	41 55                	push   %r13
   7:	41 54                	push   %r12
   9:	53                   	push   %rbx
   a:	48 83 ec 38          	sub    $0x38,%rsp
   e:	49 89 f0             	mov    %rsi,%r8
  11:	48 8b 77 08          	mov    0x8(%rdi),%rsi
  15:	49 39 f0             	cmp    %rsi,%r8
  18:	0f 87 02 03 00 00    	ja     320 <rust_prepare+0x320>
  1e:	b8 01 00 00 00       	mov    $0x1,%eax
  23:	0f 84 e5 02 00 00    	je     30e <rust_prepare+0x30e>
  29:	48 8b 07             	mov    (%rdi),%rax
  2c:	49 8d 78 01          	lea    0x1(%r8),%rdi
  30:	41 bb 01 00 00 00    	mov    $0x1,%r11d
  36:	48 39 f7             	cmp    %rsi,%rdi
  39:	0f 83 a4 01 00 00    	jae    1e3 <rust_prepare+0x1e3>
  3f:	49 39 f0             	cmp    %rsi,%r8
  42:	0f 83 26 03 00 00    	jae    36e <rust_prepare+0x36e>
  48:	49 89 fa             	mov    %rdi,%r10
  4b:	49 c1 e2 05          	shl    $0x5,%r10
  4f:	49 01 c2             	add    %rax,%r10
  52:	4d 89 c7             	mov    %r8,%r15
  55:	49 c1 e7 05          	shl    $0x5,%r15
  59:	4e 8d 0c 38          	lea    (%rax,%r15,1),%r9
  5d:	4d 8d 58 02          	lea    0x2(%r8),%r11
  61:	84 d2                	test   %dl,%dl
  63:	74 65                	je     ca <rust_prepare+0xca>
  65:	41 8b 19             	mov    (%r9),%ebx
  68:	41 8b 2a             	mov    (%r10),%ebp
  6b:	39 eb                	cmp    %ebp,%ebx
  6d:	41 0f 92 c2          	setb   %r10b
  71:	49 39 f3             	cmp    %rsi,%r11
  74:	0f 83 bc 00 00 00    	jae    136 <rust_prepare+0x136>
  7a:	48 39 fe             	cmp    %rdi,%rsi
  7d:	48 0f 47 fe          	cmova  %rsi,%rdi
  81:	4d 8d 7c 07 40       	lea    0x40(%r15,%rax,1),%r15
  86:	41 89 ec             	mov    %ebp,%r12d
  89:	0f 1f 80 00 00 00 00 	nopl   0x0(%rax)
  90:	4d 8d 6b ff          	lea    -0x1(%r11),%r13
  94:	49 39 f5             	cmp    %rsi,%r13
  97:	0f 83 c0 02 00 00    	jae    35d <rust_prepare+0x35d>
  9d:	39 eb                	cmp    %ebp,%ebx
  9f:	41 0f 92 c6          	setb   %r14b
  a3:	45 8b 2f             	mov    (%r15),%r13d
  a6:	45 39 ec             	cmp    %r13d,%r12d
  a9:	41 0f 92 c4          	setb   %r12b
  ad:	45 30 f4             	xor    %r14b,%r12b
  b0:	0f 85 80 00 00 00    	jne    136 <rust_prepare+0x136>
  b6:	49 ff c3             	inc    %r11
  b9:	49 83 c7 20          	add    $0x20,%r15
  bd:	45 89 ec             	mov    %r13d,%r12d
  c0:	4c 39 de             	cmp    %r11,%rsi
  c3:	75 cb                	jne    90 <rust_prepare+0x90>
  c5:	48 89 f7             	mov    %rsi,%rdi
  c8:	eb 78                	jmp    142 <rust_prepare+0x142>
  ca:	41 8b 1a             	mov    (%r10),%ebx
  cd:	41 8b 29             	mov    (%r9),%ebp
  d0:	39 eb                	cmp    %ebp,%ebx
  d2:	41 0f 92 c2          	setb   %r10b
  d6:	49 39 f3             	cmp    %rsi,%r11
  d9:	73 5b                	jae    136 <rust_prepare+0x136>
  db:	89 54 24 0c          	mov    %edx,0xc(%rsp)
  df:	48 39 fe             	cmp    %rdi,%rsi
  e2:	48 0f 47 fe          	cmova  %rsi,%rdi
  e6:	4d 8d 7c 07 40       	lea    0x40(%r15,%rax,1),%r15
  eb:	48 8d 15 00 00 00 00 	lea    0x0(%rip),%rdx        # f2 <rust_prepare+0xf2>
			ee: R_X86_64_PC32	.data.rel.ro..Lanon.dfb96252628515de216be7eb04de2b15.4-0x4
  f2:	41 89 dc             	mov    %ebx,%r12d
  f5:	66 66 2e 0f 1f 84 00 	data16 cs nopw 0x0(%rax,%rax,1)
  fc:	00 00 00 00 
 100:	4d 8d 6b ff          	lea    -0x1(%r11),%r13
 104:	49 39 f5             	cmp    %rsi,%r13
 107:	0f 83 5c 02 00 00    	jae    369 <rust_prepare+0x369>
 10d:	39 eb                	cmp    %ebp,%ebx
 10f:	41 0f 92 c6          	setb   %r14b
 113:	45 8b 2f             	mov    (%r15),%r13d
 116:	45 39 e5             	cmp    %r12d,%r13d
 119:	41 0f 92 c4          	setb   %r12b
 11d:	45 30 f4             	xor    %r14b,%r12b
 120:	75 19                	jne    13b <rust_prepare+0x13b>
 122:	49 ff c3             	inc    %r11
 125:	49 83 c7 20          	add    $0x20,%r15
 129:	45 89 ec             	mov    %r13d,%r12d
 12c:	4c 39 de             	cmp    %r11,%rsi
 12f:	75 cf                	jne    100 <rust_prepare+0x100>
 131:	48 89 f7             	mov    %rsi,%rdi
 134:	eb 08                	jmp    13e <rust_prepare+0x13e>
 136:	4c 89 df             	mov    %r11,%rdi
 139:	eb 07                	jmp    142 <rust_prepare+0x142>
 13b:	4c 89 df             	mov    %r11,%rdi
 13e:	8b 54 24 0c          	mov    0xc(%rsp),%edx
 142:	49 89 fb             	mov    %rdi,%r11
 145:	4d 29 c3             	sub    %r8,%r11
 148:	49 83 fb 02          	cmp    $0x2,%r11
 14c:	0f 92 c3             	setb   %bl
 14f:	41 80 f2 01          	xor    $0x1,%r10b
 153:	41 08 da             	or     %bl,%r10b
 156:	0f 85 87 00 00 00    	jne    1e3 <rust_prepare+0x1e3>
 15c:	41 89 d2             	mov    %edx,%r10d
 15f:	4c 39 c6             	cmp    %r8,%rsi
 162:	4c 89 c3             	mov    %r8,%rbx
 165:	48 0f 47 de          	cmova  %rsi,%rbx
 169:	49 89 de             	mov    %rbx,%r14
 16c:	4d 29 c6             	sub    %r8,%r14
 16f:	48 89 fa             	mov    %rdi,%rdx
 172:	48 c1 e2 05          	shl    $0x5,%rdx
 176:	4c 8d 7c 02 e0       	lea    -0x20(%rdx,%rax,1),%r15
 17b:	49 c7 c4 ff ff ff ff 	mov    $0xffffffffffffffff,%r12
 182:	4d 89 dd             	mov    %r11,%r13
 185:	66 66 2e 0f 1f 84 00 	data16 cs nopw 0x0(%rax,%rax,1)
 18c:	00 00 00 00 
 190:	4b 8d 14 26          	lea    (%r14,%r12,1),%rdx
 194:	48 83 fa ff          	cmp    $0xffffffffffffffff,%rdx
 198:	0f 84 ae 01 00 00    	je     34c <rust_prepare+0x34c>
 19e:	4a 8d 2c 27          	lea    (%rdi,%r12,1),%rbp
 1a2:	48 39 f5             	cmp    %rsi,%rbp
 1a5:	0f 83 a6 01 00 00    	jae    351 <rust_prepare+0x351>
 1ab:	c4 c1 7c 10 01       	vmovups (%r9),%ymm0
 1b0:	c5 fc 11 44 24 10    	vmovups %ymm0,0x10(%rsp)
 1b6:	c4 c1 7c 10 07       	vmovups (%r15),%ymm0
 1bb:	c4 c1 7c 11 01       	vmovups %ymm0,(%r9)
 1c0:	c5 fc 10 44 24 10    	vmovups 0x10(%rsp),%ymm0
 1c6:	c4 c1 7c 11 07       	vmovups %ymm0,(%r15)
 1cb:	49 83 c1 20          	add    $0x20,%r9
 1cf:	49 83 c5 fe          	add    $0xfffffffffffffffe,%r13
 1d3:	49 ff cc             	dec    %r12
 1d6:	49 83 c7 e0          	add    $0xffffffffffffffe0,%r15
 1da:	49 83 fd 01          	cmp    $0x1,%r13
 1de:	77 b0                	ja     190 <rust_prepare+0x190>
 1e0:	44 89 d2             	mov    %r10d,%edx
 1e3:	48 39 f7             	cmp    %rsi,%rdi
 1e6:	41 0f 93 c1          	setae  %r9b
 1ea:	49 83 fb 20          	cmp    $0x20,%r11
 1ee:	41 0f 93 c2          	setae  %r10b
 1f2:	45 08 ca             	or     %r9b,%r10b
 1f5:	0f 85 0e 01 00 00    	jne    309 <rust_prepare+0x309>
 1fb:	84 d2                	test   %dl,%dl
 1fd:	0f 84 8c 00 00 00    	je     28f <rust_prepare+0x28f>
 203:	48 89 fa             	mov    %rdi,%rdx
 206:	48 c1 e2 05          	shl    $0x5,%rdx
 20a:	48 01 d0             	add    %rdx,%rax
 20d:	48 8d 15 00 00 00 00 	lea    0x0(%rip),%rdx        # 214 <rust_prepare+0x214>
			210: R_X86_64_PC32	.data.rel.ro..Lanon.dfb96252628515de216be7eb04de2b15.5-0x4
 214:	66 66 66 2e 0f 1f 84 	data16 data16 cs nopw 0x0(%rax,%rax,1)
 21b:	00 00 00 00 00 
 220:	49 89 c2             	mov    %rax,%r10
 223:	49 89 f9             	mov    %rdi,%r9
 226:	4c 39 c7             	cmp    %r8,%rdi
 229:	76 46                	jbe    271 <rust_prepare+0x271>
 22b:	0f 1f 44 00 00       	nopl   0x0(%rax,%rax,1)
 230:	49 39 f1             	cmp    %rsi,%r9
 233:	0f 83 02 01 00 00    	jae    33b <rust_prepare+0x33b>
 239:	45 8b 5a e0          	mov    -0x20(%r10),%r11d
 23d:	45 3b 1a             	cmp    (%r10),%r11d
 240:	73 2f                	jae    271 <rust_prepare+0x271>
 242:	49 ff c9             	dec    %r9
 245:	4d 8d 5a e0          	lea    -0x20(%r10),%r11
 249:	c4 c1 7c 10 03       	vmovups (%r11),%ymm0
 24e:	c5 fc 11 44 24 10    	vmovups %ymm0,0x10(%rsp)
 254:	c4 c1 7c 10 02       	vmovups (%r10),%ymm0
 259:	c4 c1 7c 11 03       	vmovups %ymm0,(%r11)
 25e:	c5 fc 10 44 24 10    	vmovups 0x10(%rsp),%ymm0
 264:	c4 c1 7c 11 02       	vmovups %ymm0,(%r10)
 269:	4d 89 da             	mov    %r11,%r10
 26c:	4d 39 c1             	cmp    %r8,%r9
 26f:	77 bf                	ja     230 <rust_prepare+0x230>
 271:	48 ff c7             	inc    %rdi
 274:	48 39 f7             	cmp    %rsi,%rdi
 277:	0f 83 8c 00 00 00    	jae    309 <rust_prepare+0x309>
 27d:	49 89 f9             	mov    %rdi,%r9
 280:	4d 29 c1             	sub    %r8,%r9
 283:	48 83 c0 20          	add    $0x20,%rax
 287:	49 83 f9 20          	cmp    $0x20,%r9
 28b:	72 93                	jb     220 <rust_prepare+0x220>
 28d:	eb 7a                	jmp    309 <rust_prepare+0x309>
 28f:	48 89 fa             	mov    %rdi,%rdx
 292:	48 c1 e2 05          	shl    $0x5,%rdx
 296:	48 01 d0             	add    %rdx,%rax
 299:	48 8d 15 00 00 00 00 	lea    0x0(%rip),%rdx        # 2a0 <rust_prepare+0x2a0>
			29c: R_X86_64_PC32	.data.rel.ro..Lanon.dfb96252628515de216be7eb04de2b15.5-0x4
 2a0:	49 89 c2             	mov    %rax,%r10
 2a3:	49 89 f9             	mov    %rdi,%r9
 2a6:	4c 39 c7             	cmp    %r8,%rdi
 2a9:	76 46                	jbe    2f1 <rust_prepare+0x2f1>
 2ab:	0f 1f 44 00 00       	nopl   0x0(%rax,%rax,1)
 2b0:	49 39 f1             	cmp    %rsi,%r9
 2b3:	0f 83 82 00 00 00    	jae    33b <rust_prepare+0x33b>
 2b9:	45 8b 1a             	mov    (%r10),%r11d
 2bc:	45 3b 5a e0          	cmp    -0x20(%r10),%r11d
 2c0:	73 2f                	jae    2f1 <rust_prepare+0x2f1>
 2c2:	49 ff c9             	dec    %r9
 2c5:	4d 8d 5a e0          	lea    -0x20(%r10),%r11
 2c9:	c4 c1 7c 10 03       	vmovups (%r11),%ymm0
 2ce:	c5 fc 11 44 24 10    	vmovups %ymm0,0x10(%rsp)
 2d4:	c4 c1 7c 10 02       	vmovups (%r10),%ymm0
 2d9:	c4 c1 7c 11 03       	vmovups %ymm0,(%r11)
 2de:	c5 fc 10 44 24 10    	vmovups 0x10(%rsp),%ymm0
 2e4:	c4 c1 7c 11 02       	vmovups %ymm0,(%r10)
 2e9:	4d 89 da             	mov    %r11,%r10
 2ec:	4d 39 c1             	cmp    %r8,%r9
 2ef:	77 bf                	ja     2b0 <rust_prepare+0x2b0>
 2f1:	48 ff c7             	inc    %rdi
 2f4:	48 39 f7             	cmp    %rsi,%rdi
 2f7:	73 10                	jae    309 <rust_prepare+0x309>
 2f9:	49 89 f9             	mov    %rdi,%r9
 2fc:	4d 29 c1             	sub    %r8,%r9
 2ff:	48 83 c0 20          	add    $0x20,%rax
 303:	49 83 f9 20          	cmp    $0x20,%r9
 307:	72 97                	jb     2a0 <rust_prepare+0x2a0>
 309:	48 89 39             	mov    %rdi,(%rcx)
 30c:	31 c0                	xor    %eax,%eax
 30e:	48 83 c4 38          	add    $0x38,%rsp
 312:	5b                   	pop    %rbx
 313:	41 5c                	pop    %r12
 315:	41 5d                	pop    %r13
 317:	41 5e                	pop    %r14
 319:	41 5f                	pop    %r15
 31b:	5d                   	pop    %rbp
 31c:	c5 f8 77             	vzeroupper
 31f:	c3                   	ret
 320:	48 8d 3d 00 00 00 00 	lea    0x0(%rip),%rdi        # 327 <rust_prepare+0x327>
			323: R_X86_64_PC32	.rodata..Lanon.dfb96252628515de216be7eb04de2b15.0-0x4
 327:	48 8d 15 00 00 00 00 	lea    0x0(%rip),%rdx        # 32e <rust_prepare+0x32e>
			32a: R_X86_64_PC32	.data.rel.ro..Lanon.dfb96252628515de216be7eb04de2b15.2-0x4
 32e:	be 22 00 00 00       	mov    $0x22,%esi
 333:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 339 <rust_prepare+0x339>
			335: R_X86_64_GOTPCREL	_RNvNtCsiNekjdl96nZ_4core9panicking5panic-0x4
 339:	eb 0f                	jmp    34a <rust_prepare+0x34a>
 33b:	4d 89 c8             	mov    %r9,%r8
 33e:	4c 89 c7             	mov    %r8,%rdi
 341:	c5 f8 77             	vzeroupper
 344:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 34a <rust_prepare+0x34a>
			346: R_X86_64_GOTPCREL	_RNvNtCsiNekjdl96nZ_4core9panicking18panic_bounds_check-0x4
 34a:	0f 0b                	ud2
 34c:	49 89 d8             	mov    %rbx,%r8
 34f:	eb 03                	jmp    354 <rust_prepare+0x354>
 351:	49 89 e8             	mov    %rbp,%r8
 354:	48 8d 15 00 00 00 00 	lea    0x0(%rip),%rdx        # 35b <rust_prepare+0x35b>
			357: R_X86_64_PC32	.data.rel.ro..Lanon.dfb96252628515de216be7eb04de2b15.6-0x4
 35b:	eb e1                	jmp    33e <rust_prepare+0x33e>
 35d:	49 89 f8             	mov    %rdi,%r8
 360:	48 8d 15 00 00 00 00 	lea    0x0(%rip),%rdx        # 367 <rust_prepare+0x367>
			363: R_X86_64_PC32	.data.rel.ro..Lanon.dfb96252628515de216be7eb04de2b15.4-0x4
 367:	eb d5                	jmp    33e <rust_prepare+0x33e>
 369:	49 89 f8             	mov    %rdi,%r8
 36c:	eb d0                	jmp    33e <rust_prepare+0x33e>
 36e:	48 8d 15 00 00 00 00 	lea    0x0(%rip),%rdx        # 375 <rust_prepare+0x375>
			371: R_X86_64_PC32	.data.rel.ro..Lanon.dfb96252628515de216be7eb04de2b15.3-0x4
 375:	eb c7                	jmp    33e <rust_prepare+0x33e>
 377:	ff 15 00 00 00 00    	call   *0x0(%rip)        # 37d <rust_prepare+0x37d>
			379: R_X86_64_GOTPCREL	_RNvNtCsiNekjdl96nZ_4core9panicking19panic_cannot_unwind-0x4
