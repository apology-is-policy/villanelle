
counted.o:     file format elf64-x86-64


Disassembly of section .text:

0000000000000000 <vn2_call_boundary_depth>:
   0:	b8 02 00 00 00       	mov    $0x2,%eax
   5:	49 89 f8             	mov    %rdi,%r8
   8:	49 89 d1             	mov    %rdx,%r9
   b:	49 29 f9             	sub    %rdi,%r9
   e:	4d 29 c8             	sub    %r9,%r8
  11:	72 24                	jb     37 <vn2_call_boundary_depth+0x37>
  13:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
  1a:	84 00 00 00 00 00 
  20:	48 01 f6             	add    %rsi,%rsi
  23:	48 29 d6             	sub    %rdx,%rsi
  26:	4c 89 c7             	mov    %r8,%rdi
  29:	48 ff c0             	inc    %rax
  2c:	49 89 d1             	mov    %rdx,%r9
  2f:	49 29 f9             	sub    %rdi,%r9
  32:	4d 29 c8             	sub    %r9,%r8
  35:	73 e9                	jae    20 <vn2_call_boundary_depth+0x20>
  37:	49 89 d0             	mov    %rdx,%r8
  3a:	49 29 f0             	sub    %rsi,%r8
  3d:	4c 39 c6             	cmp    %r8,%rsi
  40:	73 0b                	jae    4d <vn2_call_boundary_depth+0x4d>
  42:	48 01 f6             	add    %rsi,%rsi
  45:	48 01 ff             	add    %rdi,%rdi
  48:	49 89 f8             	mov    %rdi,%r8
  4b:	eb dc                	jmp    29 <vn2_call_boundary_depth+0x29>
  4d:	48 89 01             	mov    %rax,(%rcx)
  50:	31 c0                	xor    %eax,%eax
  52:	c3                   	ret
  53:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
  5a:	84 00 00 00 00 00 

0000000000000060 <vn2_call_boundary_power>:
  60:	49 89 ca             	mov    %rcx,%r10
  63:	49 29 f2             	sub    %rsi,%r10
  66:	49 89 f9             	mov    %rdi,%r9
  69:	4d 29 d1             	sub    %r10,%r9
  6c:	73 5f                	jae    cd <vn2_call_boundary_power+0x6d>
  6e:	b8 01 00 00 00       	mov    $0x1,%eax
  73:	4c 39 d2             	cmp    %r10,%rdx
  76:	0f 83 a1 00 00 00    	jae    11d <vn2_call_boundary_power+0xbd>
  7c:	48 01 f7             	add    %rsi,%rdi
  7f:	48 01 f2             	add    %rsi,%rdx
  82:	b8 02 00 00 00       	mov    $0x2,%eax
  87:	48 89 fe             	mov    %rdi,%rsi
  8a:	49 89 c9             	mov    %rcx,%r9
  8d:	49 29 f9             	sub    %rdi,%r9
  90:	4c 29 ce             	sub    %r9,%rsi
  93:	72 22                	jb     b7 <vn2_call_boundary_power+0x57>
  95:	66 66 2e 0f 1f 84 00 	data16 cs nopw 0x0(%rax,%rax,1)
  9c:	00 00 00 00 
  a0:	48 01 d2             	add    %rdx,%rdx
  a3:	48 29 ca             	sub    %rcx,%rdx
  a6:	48 89 f7             	mov    %rsi,%rdi
  a9:	48 ff c0             	inc    %rax
  ac:	49 89 c9             	mov    %rcx,%r9
  af:	49 29 f9             	sub    %rdi,%r9
  b2:	4c 29 ce             	sub    %r9,%rsi
  b5:	73 e9                	jae    a0 <vn2_call_boundary_power+0x40>
  b7:	48 89 ce             	mov    %rcx,%rsi
  ba:	48 29 d6             	sub    %rdx,%rsi
  bd:	48 39 f2             	cmp    %rsi,%rdx
  c0:	73 5b                	jae    11d <vn2_call_boundary_power+0xbd>
  c2:	48 01 d2             	add    %rdx,%rdx
  c5:	48 01 ff             	add    %rdi,%rdi
  c8:	48 89 fe             	mov    %rdi,%rsi
  cb:	eb dc                	jmp    a9 <vn2_call_boundary_power+0x49>
  cd:	4c 29 d2             	sub    %r10,%rdx
  d0:	b8 02 00 00 00       	mov    $0x2,%eax
  d5:	4c 89 ce             	mov    %r9,%rsi
  d8:	48 89 cf             	mov    %rcx,%rdi
  db:	4c 29 cf             	sub    %r9,%rdi
  de:	48 29 fe             	sub    %rdi,%rsi
  e1:	72 24                	jb     107 <vn2_call_boundary_power+0xa7>
  e3:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
  ea:	84 00 00 00 00 00 
  f0:	48 01 d2             	add    %rdx,%rdx
  f3:	48 29 ca             	sub    %rcx,%rdx
  f6:	49 89 f1             	mov    %rsi,%r9
  f9:	48 ff c0             	inc    %rax
  fc:	48 89 cf             	mov    %rcx,%rdi
  ff:	4c 29 cf             	sub    %r9,%rdi
 102:	48 29 fe             	sub    %rdi,%rsi
 105:	73 e9                	jae    f0 <vn2_call_boundary_power+0x90>
 107:	48 89 ce             	mov    %rcx,%rsi
 10a:	48 29 d6             	sub    %rdx,%rsi
 10d:	48 39 f2             	cmp    %rsi,%rdx
 110:	73 0b                	jae    11d <vn2_call_boundary_power+0xbd>
 112:	48 01 d2             	add    %rdx,%rdx
 115:	4d 01 c9             	add    %r9,%r9
 118:	4c 89 ce             	mov    %r9,%rsi
 11b:	eb dc                	jmp    f9 <vn2_call_boundary_power+0x99>
 11d:	49 89 00             	mov    %rax,(%r8)
 120:	31 c0                	xor    %eax,%eax
 122:	c3                   	ret
 123:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
 12a:	84 00 00 00 00 00 

0000000000000130 <vn2_call_bench_prepare>:
 130:	53                   	push   %rbx
 131:	48 83 ec 10          	sub    $0x10,%rsp
 135:	48 89 cb             	mov    %rcx,%rbx
 138:	48 89 f0             	mov    %rsi,%rax
 13b:	84 d2                	test   %dl,%dl
 13d:	48 8b 17             	mov    (%rdi),%rdx
 140:	48 8b 77 08          	mov    0x8(%rdi),%rsi
 144:	0f 95 04 24          	setne  (%rsp)
 148:	48 89 e1             	mov    %rsp,%rcx
 14b:	4c 8d 44 24 08       	lea    0x8(%rsp),%r8
 150:	48 89 d7             	mov    %rdx,%rdi
 153:	48 89 c2             	mov    %rax,%rdx
 156:	e8 55 00 00 00       	call   1b0 <vn2_ctrl_4>
 15b:	89 c1                	mov    %eax,%ecx
 15d:	b8 01 00 00 00       	mov    $0x1,%eax
 162:	85 c9                	test   %ecx,%ecx
 164:	74 06                	je     16c <vn2_call_bench_prepare+0x3c>
 166:	48 83 c4 10          	add    $0x10,%rsp
 16a:	5b                   	pop    %rbx
 16b:	c3                   	ret
 16c:	48 8b 44 24 08       	mov    0x8(%rsp),%rax
 171:	48 89 03             	mov    %rax,(%rbx)
 174:	31 c0                	xor    %eax,%eax
 176:	48 83 c4 10          	add    $0x10,%rsp
 17a:	5b                   	pop    %rbx
 17b:	c3                   	ret
 17c:	0f 1f 40 00          	nopl   0x0(%rax)

0000000000000180 <vn2_call_comparator_27e8_benchrule_27e9__2e_compare>:
 180:	8b 0e                	mov    (%rsi),%ecx
 182:	8b 12                	mov    (%rdx),%edx
 184:	b8 01 00 00 00       	mov    $0x1,%eax
 189:	39 d1                	cmp    %edx,%ecx
 18b:	74 21                	je     1ae <vn2_call_comparator_27e8_benchrule_27e9__2e_compare+0x2e>
 18d:	0f b6 37             	movzbl (%rdi),%esi
 190:	89 f7                	mov    %esi,%edi
 192:	83 f7 01             	xor    $0x1,%edi
 195:	01 ff                	add    %edi,%edi
 197:	39 d1                	cmp    %edx,%ecx
 199:	b8 02 00 00 00       	mov    $0x2,%eax
 19e:	0f 47 c7             	cmova  %edi,%eax
 1a1:	85 f6                	test   %esi,%esi
 1a3:	75 09                	jne    1ae <vn2_call_comparator_27e8_benchrule_27e9__2e_compare+0x2e>
 1a5:	31 c0                	xor    %eax,%eax
 1a7:	39 d1                	cmp    %edx,%ecx
 1a9:	0f 93 c0             	setae  %al
 1ac:	01 c0                	add    %eax,%eax
 1ae:	c3                   	ret
 1af:	90                   	nop

00000000000001b0 <vn2_ctrl_4>:
 1b0:	b8 01 00 00 00       	mov    $0x1,%eax
 1b5:	48 39 d6             	cmp    %rdx,%rsi
 1b8:	74 1d                	je     1d7 <vn2_ctrl_4+0x27>
 1ba:	55                   	push   %rbp
 1bb:	41 57                	push   %r15
 1bd:	41 56                	push   %r14
 1bf:	53                   	push   %rbx
 1c0:	4c 8d 4a 01          	lea    0x1(%rdx),%r9
 1c4:	49 39 f1             	cmp    %rsi,%r9
 1c7:	75 12                	jne    1db <vn2_ctrl_4+0x2b>
 1c9:	49 89 f1             	mov    %rsi,%r9
 1cc:	4d 89 08             	mov    %r9,(%r8)
 1cf:	31 c0                	xor    %eax,%eax
 1d1:	5b                   	pop    %rbx
 1d2:	41 5e                	pop    %r14
 1d4:	41 5f                	pop    %r15
 1d6:	5d                   	pop    %rbp
 1d7:	c5 f8 77             	vzeroupper
 1da:	c3                   	ret
 1db:	49 c1 e1 05          	shl    $0x5,%r9
 1df:	48 89 d0             	mov    %rdx,%rax
 1e2:	48 c1 e0 05          	shl    $0x5,%rax
 1e6:	46 8b 0c 0f          	mov    (%rdi,%r9,1),%r9d
 1ea:	44 8b 1c 07          	mov    (%rdi,%rax,1),%r11d
 1ee:	45 39 d9             	cmp    %r11d,%r9d
 1f1:	0f 85 82 00 00 00    	jne    279 <vn2_ctrl_4+0xc9>
 1f7:	45 31 d2             	xor    %r10d,%r10d
 1fa:	4c 8d 5a 02          	lea    0x2(%rdx),%r11
 1fe:	49 89 f1             	mov    %rsi,%r9
 201:	49 39 f3             	cmp    %rsi,%r11
 204:	0f 84 99 00 00 00    	je     2a3 <vn2_ctrl_4+0xf3>
 20a:	4c 8d 4c 38 40       	lea    0x40(%rax,%rdi,1),%r9
 20f:	45 84 d2             	test   %r10b,%r10b
 212:	75 4c                	jne    260 <vn2_ctrl_4+0xb0>
 214:	eb 1a                	jmp    230 <vn2_ctrl_4+0x80>
 216:	66 2e 0f 1f 84 00 00 	cs nopw 0x0(%rax,%rax,1)
 21d:	00 00 00 
 220:	39 dd                	cmp    %ebx,%ebp
 222:	72 50                	jb     274 <vn2_ctrl_4+0xc4>
 224:	49 ff c3             	inc    %r11
 227:	49 83 c1 20          	add    $0x20,%r9
 22b:	4c 39 de             	cmp    %r11,%rsi
 22e:	74 70                	je     2a0 <vn2_ctrl_4+0xf0>
 230:	41 8b 59 e0          	mov    -0x20(%r9),%ebx
 234:	41 8b 29             	mov    (%r9),%ebp
 237:	39 dd                	cmp    %ebx,%ebp
 239:	74 e9                	je     224 <vn2_ctrl_4+0x74>
 23b:	80 39 00             	cmpb   $0x0,(%rcx)
 23e:	74 e0                	je     220 <vn2_ctrl_4+0x70>
 240:	39 dd                	cmp    %ebx,%ebp
 242:	76 e0                	jbe    224 <vn2_ctrl_4+0x74>
 244:	eb 2e                	jmp    274 <vn2_ctrl_4+0xc4>
 246:	66 2e 0f 1f 84 00 00 	cs nopw 0x0(%rax,%rax,1)
 24d:	00 00 00 
 250:	39 dd                	cmp    %ebx,%ebp
 252:	73 20                	jae    274 <vn2_ctrl_4+0xc4>
 254:	49 ff c3             	inc    %r11
 257:	49 83 c1 20          	add    $0x20,%r9
 25b:	4c 39 de             	cmp    %r11,%rsi
 25e:	74 40                	je     2a0 <vn2_ctrl_4+0xf0>
 260:	41 8b 59 e0          	mov    -0x20(%r9),%ebx
 264:	41 8b 29             	mov    (%r9),%ebp
 267:	39 dd                	cmp    %ebx,%ebp
 269:	74 09                	je     274 <vn2_ctrl_4+0xc4>
 26b:	80 39 00             	cmpb   $0x0,(%rcx)
 26e:	74 e0                	je     250 <vn2_ctrl_4+0xa0>
 270:	39 dd                	cmp    %ebx,%ebp
 272:	77 e0                	ja     254 <vn2_ctrl_4+0xa4>
 274:	4d 89 d9             	mov    %r11,%r9
 277:	eb 2a                	jmp    2a3 <vn2_ctrl_4+0xf3>
 279:	80 39 00             	cmpb   $0x0,(%rcx)
 27c:	74 11                	je     28f <vn2_ctrl_4+0xdf>
 27e:	41 b2 01             	mov    $0x1,%r10b
 281:	45 39 d9             	cmp    %r11d,%r9d
 284:	0f 86 6d ff ff ff    	jbe    1f7 <vn2_ctrl_4+0x47>
 28a:	e9 6b ff ff ff       	jmp    1fa <vn2_ctrl_4+0x4a>
 28f:	41 b2 01             	mov    $0x1,%r10b
 292:	45 39 d9             	cmp    %r11d,%r9d
 295:	0f 83 5c ff ff ff    	jae    1f7 <vn2_ctrl_4+0x47>
 29b:	e9 5a ff ff ff       	jmp    1fa <vn2_ctrl_4+0x4a>
 2a0:	49 89 f1             	mov    %rsi,%r9
 2a3:	4d 89 cb             	mov    %r9,%r11
 2a6:	49 29 d3             	sub    %rdx,%r11
 2a9:	49 83 fb 02          	cmp    $0x2,%r11
 2ad:	0f 92 c3             	setb   %bl
 2b0:	41 80 f2 01          	xor    $0x1,%r10b
 2b4:	41 08 da             	or     %bl,%r10b
 2b7:	75 71                	jne    32a <vn2_ctrl_4+0x17a>
 2b9:	4d 89 ca             	mov    %r9,%r10
 2bc:	49 c1 e2 05          	shl    $0x5,%r10
 2c0:	4d 8d 54 3a e0       	lea    -0x20(%r10,%rdi,1),%r10
 2c5:	49 8d 59 ff          	lea    -0x1(%r9),%rbx
 2c9:	48 01 f8             	add    %rdi,%rax
 2cc:	49 89 d6             	mov    %rdx,%r14
 2cf:	eb 27                	jmp    2f8 <vn2_ctrl_4+0x148>
 2d1:	66 66 66 66 66 66 2e 	data16 data16 data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
 2d8:	0f 1f 84 00 00 00 00 
 2df:	00 
 2e0:	49 83 c2 e0          	add    $0xffffffffffffffe0,%r10
 2e4:	49 83 c3 fe          	add    $0xfffffffffffffffe,%r11
 2e8:	48 ff cb             	dec    %rbx
 2eb:	48 83 c0 20          	add    $0x20,%rax
 2ef:	49 ff c6             	inc    %r14
 2f2:	49 83 fb 01          	cmp    $0x1,%r11
 2f6:	76 32                	jbe    32a <vn2_ctrl_4+0x17a>
 2f8:	49 39 de             	cmp    %rbx,%r14
 2fb:	74 e3                	je     2e0 <vn2_ctrl_4+0x130>
 2fd:	49 39 f6             	cmp    %rsi,%r14
 300:	73 de                	jae    2e0 <vn2_ctrl_4+0x130>
 302:	48 39 f3             	cmp    %rsi,%rbx
 305:	73 d9                	jae    2e0 <vn2_ctrl_4+0x130>
 307:	8b 28                	mov    (%rax),%ebp
 309:	c5 f8 10 40 08       	vmovups 0x8(%rax),%xmm0
 30e:	4c 8b 78 18          	mov    0x18(%rax),%r15
 312:	c4 c1 7c 10 0a       	vmovups (%r10),%ymm1
 317:	c5 fc 11 08          	vmovups %ymm1,(%rax)
 31b:	4d 89 7a 18          	mov    %r15,0x18(%r10)
 31f:	c4 c1 78 11 42 08    	vmovups %xmm0,0x8(%r10)
 325:	41 89 2a             	mov    %ebp,(%r10)
 328:	eb b6                	jmp    2e0 <vn2_ctrl_4+0x130>
 32a:	49 39 f1             	cmp    %rsi,%r9
 32d:	0f 84 99 fe ff ff    	je     1cc <vn2_ctrl_4+0x1c>
 333:	4c 89 c8             	mov    %r9,%rax
 336:	48 29 d0             	sub    %rdx,%rax
 339:	48 83 f8 1f          	cmp    $0x1f,%rax
 33d:	0f 87 89 fe ff ff    	ja     1cc <vn2_ctrl_4+0x1c>
 343:	4c 89 c8             	mov    %r9,%rax
 346:	48 c1 e0 05          	shl    $0x5,%rax
 34a:	48 01 c7             	add    %rax,%rdi
 34d:	0f 1f 00             	nopl   (%rax)
 350:	49 39 d1             	cmp    %rdx,%r9
 353:	75 2b                	jne    380 <vn2_ctrl_4+0x1d0>
 355:	49 ff c1             	inc    %r9
 358:	49 39 f1             	cmp    %rsi,%r9
 35b:	0f 84 6b fe ff ff    	je     1cc <vn2_ctrl_4+0x1c>
 361:	4c 89 c8             	mov    %r9,%rax
 364:	48 29 d0             	sub    %rdx,%rax
 367:	48 83 c7 20          	add    $0x20,%rdi
 36b:	48 83 f8 1f          	cmp    $0x1f,%rax
 36f:	76 df                	jbe    350 <vn2_ctrl_4+0x1a0>
 371:	e9 56 fe ff ff       	jmp    1cc <vn2_ctrl_4+0x1c>
 376:	66 2e 0f 1f 84 00 00 	cs nopw 0x0(%rax,%rax,1)
 37d:	00 00 00 
 380:	49 89 fa             	mov    %rdi,%r10
 383:	4d 89 cb             	mov    %r9,%r11
 386:	eb 0d                	jmp    395 <vn2_ctrl_4+0x1e5>
 388:	0f 1f 84 00 00 00 00 	nopl   0x0(%rax,%rax,1)
 38f:	00 
 390:	4c 39 da             	cmp    %r11,%rdx
 393:	74 c0                	je     355 <vn2_ctrl_4+0x1a5>
 395:	4c 89 db             	mov    %r11,%rbx
 398:	4c 89 d0             	mov    %r10,%rax
 39b:	45 8b 52 e0          	mov    -0x20(%r10),%r10d
 39f:	44 8b 18             	mov    (%rax),%r11d
 3a2:	45 39 d3             	cmp    %r10d,%r11d
 3a5:	74 ae                	je     355 <vn2_ctrl_4+0x1a5>
 3a7:	80 39 00             	cmpb   $0x0,(%rcx)
 3aa:	74 14                	je     3c0 <vn2_ctrl_4+0x210>
 3ac:	45 39 d3             	cmp    %r10d,%r11d
 3af:	77 14                	ja     3c5 <vn2_ctrl_4+0x215>
 3b1:	eb a2                	jmp    355 <vn2_ctrl_4+0x1a5>
 3b3:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
 3ba:	84 00 00 00 00 00 
 3c0:	45 39 d3             	cmp    %r10d,%r11d
 3c3:	73 90                	jae    355 <vn2_ctrl_4+0x1a5>
 3c5:	4c 8d 5b ff          	lea    -0x1(%rbx),%r11
 3c9:	4c 8d 50 e0          	lea    -0x20(%rax),%r10
 3cd:	48 39 f3             	cmp    %rsi,%rbx
 3d0:	73 be                	jae    390 <vn2_ctrl_4+0x1e0>
 3d2:	49 39 f3             	cmp    %rsi,%r11
 3d5:	73 b9                	jae    390 <vn2_ctrl_4+0x1e0>
 3d7:	8b 58 e0             	mov    -0x20(%rax),%ebx
 3da:	c5 f8 10 40 e8       	vmovups -0x18(%rax),%xmm0
 3df:	4c 8b 70 f8          	mov    -0x8(%rax),%r14
 3e3:	c5 fc 10 08          	vmovups (%rax),%ymm1
 3e7:	c4 c1 7c 11 0a       	vmovups %ymm1,(%r10)
 3ec:	4c 89 70 18          	mov    %r14,0x18(%rax)
 3f0:	c5 f8 11 40 08       	vmovups %xmm0,0x8(%rax)
 3f5:	89 18                	mov    %ebx,(%rax)
 3f7:	eb 97                	jmp    390 <vn2_ctrl_4+0x1e0>
 3f9:	0f 1f 80 00 00 00 00 	nopl   0x0(%rax)

0000000000000400 <vn2_call_prepare_run_27e8_benchrule_27e9_>:
 400:	49 89 c8             	mov    %rcx,%r8
 403:	48 89 d1             	mov    %rdx,%rcx
 406:	48 89 f2             	mov    %rsi,%rdx
 409:	48 8b 07             	mov    (%rdi),%rax
 40c:	48 8b 77 08          	mov    0x8(%rdi),%rsi
 410:	48 89 c7             	mov    %rax,%rdi
 413:	e9 98 fd ff ff       	jmp    1b0 <vn2_ctrl_4>
 418:	0f 1f 84 00 00 00 00 	nopl   0x0(%rax,%rax,1)
 41f:	00 

0000000000000420 <vn2_call_natural_run_27e8_benchrule_27e9_>:
 420:	48 8b 47 08          	mov    0x8(%rdi),%rax
 424:	4c 8d 5e 01          	lea    0x1(%rsi),%r11
 428:	49 39 c3             	cmp    %rax,%r11
 42b:	75 0b                	jne    438 <vn2_call_natural_run_27e8_benchrule_27e9_+0x18>
 42d:	31 ff                	xor    %edi,%edi
 42f:	48 89 01             	mov    %rax,(%rcx)
 432:	41 88 38             	mov    %dil,(%r8)
 435:	31 c0                	xor    %eax,%eax
 437:	c3                   	ret
 438:	53                   	push   %rbx
 439:	4c 8b 0f             	mov    (%rdi),%r9
 43c:	49 c1 e3 05          	shl    $0x5,%r11
 440:	49 89 f2             	mov    %rsi,%r10
 443:	49 c1 e2 05          	shl    $0x5,%r10
 447:	47 8b 1c 19          	mov    (%r9,%r11,1),%r11d
 44b:	43 8b 1c 11          	mov    (%r9,%r10,1),%ebx
 44f:	41 39 db             	cmp    %ebx,%r11d
 452:	75 4c                	jne    4a0 <vn2_call_natural_run_27e8_benchrule_27e9_+0x80>
 454:	31 ff                	xor    %edi,%edi
 456:	48 83 c6 02          	add    $0x2,%rsi
 45a:	48 39 c6             	cmp    %rax,%rsi
 45d:	0f 84 9e 00 00 00    	je     501 <vn2_call_natural_run_27e8_benchrule_27e9_+0xe1>
 463:	40 84 ff             	test   %dil,%dil
 466:	74 47                	je     4af <vn2_call_natural_run_27e8_benchrule_27e9_+0x8f>
 468:	4f 8d 4c 0a 40       	lea    0x40(%r10,%r9,1),%r9
 46d:	eb 16                	jmp    485 <vn2_call_natural_run_27e8_benchrule_27e9_+0x65>
 46f:	90                   	nop
 470:	45 39 d3             	cmp    %r10d,%r11d
 473:	73 74                	jae    4e9 <vn2_call_natural_run_27e8_benchrule_27e9_+0xc9>
 475:	48 ff c6             	inc    %rsi
 478:	49 83 c1 20          	add    $0x20,%r9
 47c:	48 39 f0             	cmp    %rsi,%rax
 47f:	0f 84 7c 00 00 00    	je     501 <vn2_call_natural_run_27e8_benchrule_27e9_+0xe1>
 485:	45 8b 51 e0          	mov    -0x20(%r9),%r10d
 489:	45 8b 19             	mov    (%r9),%r11d
 48c:	40 b7 01             	mov    $0x1,%dil
 48f:	45 39 d3             	cmp    %r10d,%r11d
 492:	74 55                	je     4e9 <vn2_call_natural_run_27e8_benchrule_27e9_+0xc9>
 494:	80 3a 00             	cmpb   $0x0,(%rdx)
 497:	74 d7                	je     470 <vn2_call_natural_run_27e8_benchrule_27e9_+0x50>
 499:	45 39 d3             	cmp    %r10d,%r11d
 49c:	77 d7                	ja     475 <vn2_call_natural_run_27e8_benchrule_27e9_+0x55>
 49e:	eb 49                	jmp    4e9 <vn2_call_natural_run_27e8_benchrule_27e9_+0xc9>
 4a0:	80 3a 00             	cmpb   $0x0,(%rdx)
 4a3:	74 49                	je     4ee <vn2_call_natural_run_27e8_benchrule_27e9_+0xce>
 4a5:	40 b7 01             	mov    $0x1,%dil
 4a8:	41 39 db             	cmp    %ebx,%r11d
 4ab:	76 a7                	jbe    454 <vn2_call_natural_run_27e8_benchrule_27e9_+0x34>
 4ad:	eb a7                	jmp    456 <vn2_call_natural_run_27e8_benchrule_27e9_+0x36>
 4af:	4b 8d 7c 0a 40       	lea    0x40(%r10,%r9,1),%rdi
 4b4:	eb 1b                	jmp    4d1 <vn2_call_natural_run_27e8_benchrule_27e9_+0xb1>
 4b6:	66 2e 0f 1f 84 00 00 	cs nopw 0x0(%rax,%rax,1)
 4bd:	00 00 00 
 4c0:	45 39 ca             	cmp    %r9d,%r10d
 4c3:	77 22                	ja     4e7 <vn2_call_natural_run_27e8_benchrule_27e9_+0xc7>
 4c5:	48 ff c6             	inc    %rsi
 4c8:	48 83 c7 20          	add    $0x20,%rdi
 4cc:	48 39 f0             	cmp    %rsi,%rax
 4cf:	74 2e                	je     4ff <vn2_call_natural_run_27e8_benchrule_27e9_+0xdf>
 4d1:	44 8b 4f e0          	mov    -0x20(%rdi),%r9d
 4d5:	44 8b 17             	mov    (%rdi),%r10d
 4d8:	45 39 ca             	cmp    %r9d,%r10d
 4db:	74 e8                	je     4c5 <vn2_call_natural_run_27e8_benchrule_27e9_+0xa5>
 4dd:	80 3a 00             	cmpb   $0x0,(%rdx)
 4e0:	75 de                	jne    4c0 <vn2_call_natural_run_27e8_benchrule_27e9_+0xa0>
 4e2:	45 39 ca             	cmp    %r9d,%r10d
 4e5:	73 de                	jae    4c5 <vn2_call_natural_run_27e8_benchrule_27e9_+0xa5>
 4e7:	31 ff                	xor    %edi,%edi
 4e9:	48 89 f0             	mov    %rsi,%rax
 4ec:	eb 13                	jmp    501 <vn2_call_natural_run_27e8_benchrule_27e9_+0xe1>
 4ee:	40 b7 01             	mov    $0x1,%dil
 4f1:	41 39 db             	cmp    %ebx,%r11d
 4f4:	0f 83 5a ff ff ff    	jae    454 <vn2_call_natural_run_27e8_benchrule_27e9_+0x34>
 4fa:	e9 57 ff ff ff       	jmp    456 <vn2_call_natural_run_27e8_benchrule_27e9_+0x36>
 4ff:	31 ff                	xor    %edi,%edi
 501:	5b                   	pop    %rbx
 502:	48 89 01             	mov    %rax,(%rcx)
 505:	41 88 38             	mov    %dil,(%r8)
 508:	31 c0                	xor    %eax,%eax
 50a:	c3                   	ret
 50b:	0f 1f 44 00 00       	nopl   0x0(%rax,%rax,1)

0000000000000510 <vn2_call_reverse_run_27e8_benchrow_27e9_>:
 510:	48 89 d0             	mov    %rdx,%rax
 513:	48 29 f0             	sub    %rsi,%rax
 516:	48 83 f8 02          	cmp    $0x2,%rax
 51a:	73 06                	jae    522 <vn2_call_reverse_run_27e8_benchrow_27e9_+0x12>
 51c:	31 c0                	xor    %eax,%eax
 51e:	c5 f8 77             	vzeroupper
 521:	c3                   	ret
 522:	4c 8b 0f             	mov    (%rdi),%r9
 525:	48 8b 4f 08          	mov    0x8(%rdi),%rcx
 529:	48 89 d7             	mov    %rdx,%rdi
 52c:	48 c1 e7 05          	shl    $0x5,%rdi
 530:	4a 8d 7c 0f e0       	lea    -0x20(%rdi,%r9,1),%rdi
 535:	48 ff ca             	dec    %rdx
 538:	49 89 f0             	mov    %rsi,%r8
 53b:	49 c1 e0 05          	shl    $0x5,%r8
 53f:	4d 01 c8             	add    %r9,%r8
 542:	eb 24                	jmp    568 <vn2_call_reverse_run_27e8_benchrow_27e9_+0x58>
 544:	66 66 66 2e 0f 1f 84 	data16 data16 cs nopw 0x0(%rax,%rax,1)
 54b:	00 00 00 00 00 
 550:	48 83 c7 e0          	add    $0xffffffffffffffe0,%rdi
 554:	48 83 c0 fe          	add    $0xfffffffffffffffe,%rax
 558:	48 ff ca             	dec    %rdx
 55b:	49 83 c0 20          	add    $0x20,%r8
 55f:	48 ff c6             	inc    %rsi
 562:	48 83 f8 01          	cmp    $0x1,%rax
 566:	76 b4                	jbe    51c <vn2_call_reverse_run_27e8_benchrow_27e9_+0xc>
 568:	48 39 d6             	cmp    %rdx,%rsi
 56b:	74 e3                	je     550 <vn2_call_reverse_run_27e8_benchrow_27e9_+0x40>
 56d:	48 39 ce             	cmp    %rcx,%rsi
 570:	73 de                	jae    550 <vn2_call_reverse_run_27e8_benchrow_27e9_+0x40>
 572:	48 39 ca             	cmp    %rcx,%rdx
 575:	73 d9                	jae    550 <vn2_call_reverse_run_27e8_benchrow_27e9_+0x40>
 577:	45 8b 08             	mov    (%r8),%r9d
 57a:	c4 c1 78 10 40 08    	vmovups 0x8(%r8),%xmm0
 580:	4d 8b 50 18          	mov    0x18(%r8),%r10
 584:	c5 fc 10 0f          	vmovups (%rdi),%ymm1
 588:	c4 c1 7c 11 08       	vmovups %ymm1,(%r8)
 58d:	4c 89 57 18          	mov    %r10,0x18(%rdi)
 591:	c5 f8 11 47 08       	vmovups %xmm0,0x8(%rdi)
 596:	44 89 0f             	mov    %r9d,(%rdi)
 599:	eb b5                	jmp    550 <vn2_call_reverse_run_27e8_benchrow_27e9_+0x40>
 59b:	0f 1f 44 00 00       	nopl   0x0(%rax,%rax,1)

00000000000005a0 <vn2_call_insert_at_27e8_benchrule_27e9_>:
 5a0:	48 39 f2             	cmp    %rsi,%rdx
 5a3:	75 06                	jne    5ab <vn2_call_insert_at_27e8_benchrule_27e9_+0xb>
 5a5:	31 c0                	xor    %eax,%eax
 5a7:	c5 f8 77             	vzeroupper
 5aa:	c3                   	ret
 5ab:	48 8b 47 08          	mov    0x8(%rdi),%rax
 5af:	49 89 d0             	mov    %rdx,%r8
 5b2:	49 c1 e0 05          	shl    $0x5,%r8
 5b6:	4c 03 07             	add    (%rdi),%r8
 5b9:	eb 0a                	jmp    5c5 <vn2_call_insert_at_27e8_benchrule_27e9_+0x25>
 5bb:	0f 1f 44 00 00       	nopl   0x0(%rax,%rax,1)
 5c0:	48 39 d6             	cmp    %rdx,%rsi
 5c3:	74 e0                	je     5a5 <vn2_call_insert_at_27e8_benchrule_27e9_+0x5>
 5c5:	49 89 d1             	mov    %rdx,%r9
 5c8:	4c 89 c7             	mov    %r8,%rdi
 5cb:	41 8b 50 e0          	mov    -0x20(%r8),%edx
 5cf:	45 8b 00             	mov    (%r8),%r8d
 5d2:	41 39 d0             	cmp    %edx,%r8d
 5d5:	74 ce                	je     5a5 <vn2_call_insert_at_27e8_benchrule_27e9_+0x5>
 5d7:	80 39 00             	cmpb   $0x0,(%rcx)
 5da:	74 14                	je     5f0 <vn2_call_insert_at_27e8_benchrule_27e9_+0x50>
 5dc:	41 39 d0             	cmp    %edx,%r8d
 5df:	77 14                	ja     5f5 <vn2_call_insert_at_27e8_benchrule_27e9_+0x55>
 5e1:	eb c2                	jmp    5a5 <vn2_call_insert_at_27e8_benchrule_27e9_+0x5>
 5e3:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
 5ea:	84 00 00 00 00 00 
 5f0:	41 39 d0             	cmp    %edx,%r8d
 5f3:	73 b0                	jae    5a5 <vn2_call_insert_at_27e8_benchrule_27e9_+0x5>
 5f5:	49 8d 51 ff          	lea    -0x1(%r9),%rdx
 5f9:	4c 8d 47 e0          	lea    -0x20(%rdi),%r8
 5fd:	49 39 c1             	cmp    %rax,%r9
 600:	73 be                	jae    5c0 <vn2_call_insert_at_27e8_benchrule_27e9_+0x20>
 602:	48 39 c2             	cmp    %rax,%rdx
 605:	73 b9                	jae    5c0 <vn2_call_insert_at_27e8_benchrule_27e9_+0x20>
 607:	44 8b 4f e0          	mov    -0x20(%rdi),%r9d
 60b:	c5 f8 10 47 e8       	vmovups -0x18(%rdi),%xmm0
 610:	4c 8b 57 f8          	mov    -0x8(%rdi),%r10
 614:	c5 fc 10 0f          	vmovups (%rdi),%ymm1
 618:	c4 c1 7c 11 08       	vmovups %ymm1,(%r8)
 61d:	4c 89 57 18          	mov    %r10,0x18(%rdi)
 621:	c5 f8 11 47 08       	vmovups %xmm0,0x8(%rdi)
 626:	44 89 0f             	mov    %r9d,(%rdi)
 629:	eb 95                	jmp    5c0 <vn2_call_insert_at_27e8_benchrule_27e9_+0x20>
