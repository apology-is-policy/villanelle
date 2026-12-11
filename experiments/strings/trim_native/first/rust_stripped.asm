Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000016280 <rust_stripped>:
   16280:	55                   	push   %rbp
   16281:	41 57                	push   %r15
   16283:	41 56                	push   %r14
   16285:	41 55                	push   %r13
   16287:	41 54                	push   %r12
   16289:	53                   	push   %rbx
   1628a:	50                   	push   %rax
   1628b:	48 8b 1f             	mov    (%rdi),%rbx
   1628e:	48 8b 4f 08          	mov    0x8(%rdi),%rcx
   16292:	48 8d 04 0b          	lea    (%rbx,%rcx,1),%rax
   16296:	45 31 f6             	xor    %r14d,%r14d
   16299:	48 85 c9             	test   %rcx,%rcx
   1629c:	0f 84 39 01 00 00    	je     163db <rust_stripped+0x15b>
   162a2:	48 8d 15 56 d0 0a 00 	lea    0xad056(%rip),%rdx        # c32ff <_RNvNtNtNtCs4NRVxsYgnAr_4core7unicode12unicode_data11white_space14WHITESPACE_MAP>
   162a9:	48 89 d9             	mov    %rbx,%rcx
   162ac:	eb 2b                	jmp    162d9 <rust_stripped+0x59>
   162ae:	40 0f b6 ff          	movzbl %dil,%edi
   162b2:	0f b6 3c 3a          	movzbl (%rdx,%rdi,1),%edi
   162b6:	40 d0 ef             	shr    $1,%dil
   162b9:	40 f6 c7 01          	test   $0x1,%dil
   162bd:	0f 84 1e 01 00 00    	je     163e1 <rust_stripped+0x161>
   162c3:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
   162ca:	84 00 00 00 00 00
   162d0:	48 39 c1             	cmp    %rax,%rcx
   162d3:	0f 84 41 02 00 00    	je     1651a <rust_stripped+0x29a>
   162d9:	49 89 c8             	mov    %rcx,%r8
   162dc:	4d 89 f5             	mov    %r14,%r13
   162df:	0f b6 39             	movzbl (%rcx),%edi
   162e2:	40 84 ff             	test   %dil,%dil
   162e5:	78 09                	js     162f0 <rust_stripped+0x70>
   162e7:	49 8d 48 01          	lea    0x1(%r8),%rcx
   162eb:	eb 73                	jmp    16360 <rust_stripped+0xe0>
   162ed:	0f 1f 00             	nopl   (%rax)
   162f0:	41 89 f9             	mov    %edi,%r9d
   162f3:	41 83 e1 1f          	and    $0x1f,%r9d
   162f7:	45 0f b6 58 01       	movzbl 0x1(%r8),%r11d
   162fc:	41 83 e3 3f          	and    $0x3f,%r11d
   16300:	40 80 ff df          	cmp    $0xdf,%dil
   16304:	76 36                	jbe    1633c <rust_stripped+0xbc>
   16306:	45 0f b6 50 02       	movzbl 0x2(%r8),%r10d
   1630b:	41 c1 e3 06          	shl    $0x6,%r11d
   1630f:	41 83 e2 3f          	and    $0x3f,%r10d
   16313:	45 09 da             	or     %r11d,%r10d
   16316:	40 80 ff f0          	cmp    $0xf0,%dil
   1631a:	72 30                	jb     1634c <rust_stripped+0xcc>
   1631c:	49 8d 48 04          	lea    0x4(%r8),%rcx
   16320:	41 0f b6 78 03       	movzbl 0x3(%r8),%edi
   16325:	41 83 e1 07          	and    $0x7,%r9d
   16329:	41 c1 e1 12          	shl    $0x12,%r9d
   1632d:	41 c1 e2 06          	shl    $0x6,%r10d
   16331:	83 e7 3f             	and    $0x3f,%edi
   16334:	44 09 d7             	or     %r10d,%edi
   16337:	44 09 cf             	or     %r9d,%edi
   1633a:	eb 24                	jmp    16360 <rust_stripped+0xe0>
   1633c:	49 8d 48 02          	lea    0x2(%r8),%rcx
   16340:	41 c1 e1 06          	shl    $0x6,%r9d
   16344:	45 09 d9             	or     %r11d,%r9d
   16347:	44 89 cf             	mov    %r9d,%edi
   1634a:	eb 14                	jmp    16360 <rust_stripped+0xe0>
   1634c:	49 8d 48 03          	lea    0x3(%r8),%rcx
   16350:	41 c1 e1 0c          	shl    $0xc,%r9d
   16354:	45 09 ca             	or     %r9d,%r10d
   16357:	44 89 d7             	mov    %r10d,%edi
   1635a:	66 0f 1f 44 00 00    	nopw   0x0(%rax,%rax,1)
   16360:	49 89 ce             	mov    %rcx,%r14
   16363:	4d 29 c6             	sub    %r8,%r14
   16366:	4d 01 ee             	add    %r13,%r14
   16369:	44 8d 47 f7          	lea    -0x9(%rdi),%r8d
   1636d:	41 83 f8 05          	cmp    $0x5,%r8d
   16371:	0f 82 59 ff ff ff    	jb     162d0 <rust_stripped+0x50>
   16377:	83 ff 20             	cmp    $0x20,%edi
   1637a:	0f 84 50 ff ff ff    	je     162d0 <rust_stripped+0x50>
   16380:	81 ff 85 00 00 00    	cmp    $0x85,%edi
   16386:	72 59                	jb     163e1 <rust_stripped+0x161>
   16388:	41 89 f8             	mov    %edi,%r8d
   1638b:	41 c1 e8 08          	shr    $0x8,%r8d
   1638f:	41 83 f8 1f          	cmp    $0x1f,%r8d
   16393:	7f 1a                	jg     163af <rust_stripped+0x12f>
   16395:	45 85 c0             	test   %r8d,%r8d
   16398:	74 34                	je     163ce <rust_stripped+0x14e>
   1639a:	41 83 f8 16          	cmp    $0x16,%r8d
   1639e:	75 41                	jne    163e1 <rust_stripped+0x161>
   163a0:	81 ff 80 16 00 00    	cmp    $0x1680,%edi
   163a6:	40 0f 94 c7          	sete   %dil
   163aa:	e9 0a ff ff ff       	jmp    162b9 <rust_stripped+0x39>
   163af:	41 83 f8 20          	cmp    $0x20,%r8d
   163b3:	0f 84 f5 fe ff ff    	je     162ae <rust_stripped+0x2e>
   163b9:	41 83 f8 30          	cmp    $0x30,%r8d
   163bd:	75 22                	jne    163e1 <rust_stripped+0x161>
   163bf:	81 ff 00 30 00 00    	cmp    $0x3000,%edi
   163c5:	40 0f 94 c7          	sete   %dil
   163c9:	e9 eb fe ff ff       	jmp    162b9 <rust_stripped+0x39>
   163ce:	40 0f b6 ff          	movzbl %dil,%edi
   163d2:	0f b6 3c 3a          	movzbl (%rdx,%rdi,1),%edi
   163d6:	e9 de fe ff ff       	jmp    162b9 <rust_stripped+0x39>
   163db:	48 89 d9             	mov    %rbx,%rcx
   163de:	45 31 ed             	xor    %r13d,%r13d
   163e1:	48 39 c1             	cmp    %rax,%rcx
   163e4:	0f 84 2b 01 00 00    	je     16515 <rust_stripped+0x295>
   163ea:	48 8d 15 0e cf 0a 00 	lea    0xacf0e(%rip),%rdx        # c32ff <_RNvNtNtNtCs4NRVxsYgnAr_4core7unicode12unicode_data11white_space14WHITESPACE_MAP>
   163f1:	eb 26                	jmp    16419 <rust_stripped+0x199>
   163f3:	45 0f b6 c0          	movzbl %r8b,%r8d
   163f7:	46 0f b6 04 02       	movzbl (%rdx,%r8,1),%r8d
   163fc:	41 d0 e8             	shr    $1,%r8b
   163ff:	41 f6 c0 01          	test   $0x1,%r8b
   16403:	0f 84 06 01 00 00    	je     1650f <rust_stripped+0x28f>
   16409:	0f 1f 80 00 00 00 00 	nopl   0x0(%rax)
   16410:	48 39 c1             	cmp    %rax,%rcx
   16413:	0f 84 fc 00 00 00    	je     16515 <rust_stripped+0x295>
   16419:	48 89 c7             	mov    %rax,%rdi
   1641c:	44 0f be 40 ff       	movsbl -0x1(%rax),%r8d
   16421:	45 85 c0             	test   %r8d,%r8d
   16424:	78 1a                	js     16440 <rust_stripped+0x1c0>
   16426:	48 8d 47 ff          	lea    -0x1(%rdi),%rax
   1642a:	45 8d 48 f7          	lea    -0x9(%r8),%r9d
   1642e:	41 83 f9 05          	cmp    $0x5,%r9d
   16432:	72 dc                	jb     16410 <rust_stripped+0x190>
   16434:	eb 70                	jmp    164a6 <rust_stripped+0x226>
   16436:	66 2e 0f 1f 84 00 00 	cs nopw 0x0(%rax,%rax,1)
   1643d:	00 00 00
   16440:	44 0f b6 4f fe       	movzbl -0x2(%rdi),%r9d
   16445:	41 80 f9 c0          	cmp    $0xc0,%r9b
   16449:	7d 25                	jge    16470 <rust_stripped+0x1f0>
   1644b:	44 0f b6 57 fd       	movzbl -0x3(%rdi),%r10d
   16450:	41 80 fa c0          	cmp    $0xc0,%r10b
   16454:	7d 24                	jge    1647a <rust_stripped+0x1fa>
   16456:	48 8d 47 fc          	lea    -0x4(%rdi),%rax
   1645a:	44 0f b6 5f fc       	movzbl -0x4(%rdi),%r11d
   1645f:	41 83 e3 07          	and    $0x7,%r11d
   16463:	41 c1 e3 06          	shl    $0x6,%r11d
   16467:	41 83 e2 3f          	and    $0x3f,%r10d
   1646b:	45 09 da             	or     %r11d,%r10d
   1646e:	eb 12                	jmp    16482 <rust_stripped+0x202>
   16470:	48 8d 47 fe          	lea    -0x2(%rdi),%rax
   16474:	41 83 e1 1f          	and    $0x1f,%r9d
   16478:	eb 13                	jmp    1648d <rust_stripped+0x20d>
   1647a:	48 8d 47 fd          	lea    -0x3(%rdi),%rax
   1647e:	41 83 e2 0f          	and    $0xf,%r10d
   16482:	41 c1 e2 06          	shl    $0x6,%r10d
   16486:	41 83 e1 3f          	and    $0x3f,%r9d
   1648a:	45 09 d1             	or     %r10d,%r9d
   1648d:	41 c1 e1 06          	shl    $0x6,%r9d
   16491:	41 83 e0 3f          	and    $0x3f,%r8d
   16495:	45 09 c8             	or     %r9d,%r8d
   16498:	45 8d 48 f7          	lea    -0x9(%r8),%r9d
   1649c:	41 83 f9 05          	cmp    $0x5,%r9d
   164a0:	0f 82 6a ff ff ff    	jb     16410 <rust_stripped+0x190>
   164a6:	41 83 f8 20          	cmp    $0x20,%r8d
   164aa:	0f 84 60 ff ff ff    	je     16410 <rust_stripped+0x190>
   164b0:	41 81 f8 85 00 00 00 	cmp    $0x85,%r8d
   164b7:	72 56                	jb     1650f <rust_stripped+0x28f>
   164b9:	45 89 c1             	mov    %r8d,%r9d
   164bc:	41 c1 e9 08          	shr    $0x8,%r9d
   164c0:	41 83 f9 1f          	cmp    $0x1f,%r9d
   164c4:	7f 1b                	jg     164e1 <rust_stripped+0x261>
   164c6:	45 85 c9             	test   %r9d,%r9d
   164c9:	74 36                	je     16501 <rust_stripped+0x281>
   164cb:	41 83 f9 16          	cmp    $0x16,%r9d
   164cf:	75 3e                	jne    1650f <rust_stripped+0x28f>
   164d1:	41 81 f8 80 16 00 00 	cmp    $0x1680,%r8d
   164d8:	41 0f 94 c0          	sete   %r8b
   164dc:	e9 1e ff ff ff       	jmp    163ff <rust_stripped+0x17f>
   164e1:	41 83 f9 20          	cmp    $0x20,%r9d
   164e5:	0f 84 08 ff ff ff    	je     163f3 <rust_stripped+0x173>
   164eb:	41 83 f9 30          	cmp    $0x30,%r9d
   164ef:	75 1e                	jne    1650f <rust_stripped+0x28f>
   164f1:	41 81 f8 00 30 00 00 	cmp    $0x3000,%r8d
   164f8:	41 0f 94 c0          	sete   %r8b
   164fc:	e9 fe fe ff ff       	jmp    163ff <rust_stripped+0x17f>
   16501:	45 0f b6 c0          	movzbl %r8b,%r8d
   16505:	46 0f b6 04 02       	movzbl (%rdx,%r8,1),%r8d
   1650a:	e9 f0 fe ff ff       	jmp    163ff <rust_stripped+0x17f>
   1650f:	49 29 ce             	sub    %rcx,%r14
   16512:	49 01 fe             	add    %rdi,%r14
   16515:	4d 29 ee             	sub    %r13,%r14
   16518:	75 12                	jne    1652c <rust_stripped+0x2ac>
   1651a:	c5 f8 57 c0          	vxorps %xmm0,%xmm0,%xmm0
   1651e:	c5 f8 11 06          	vmovups %xmm0,(%rsi)
   16522:	48 c7 46 10 00 00 00 	movq   $0x0,0x10(%rsi)
   16529:	00
   1652a:	eb 3b                	jmp    16567 <rust_stripped+0x2e7>
   1652c:	48 89 f5             	mov    %rsi,%rbp
   1652f:	4d 8d 7e 01          	lea    0x1(%r14),%r15
   16533:	4c 89 ff             	mov    %r15,%rdi
   16536:	ff 15 fc 5a 0d 00    	call   *0xd5afc(%rip)        # ec038 <_DYNAMIC+0x320>
   1653c:	48 85 c0             	test   %rax,%rax
   1653f:	74 37                	je     16578 <rust_stripped+0x2f8>
   16541:	49 89 c4             	mov    %rax,%r12
   16544:	4c 01 eb             	add    %r13,%rbx
   16547:	48 89 c7             	mov    %rax,%rdi
   1654a:	48 89 de             	mov    %rbx,%rsi
   1654d:	4c 89 f2             	mov    %r14,%rdx
   16550:	ff 15 4a 69 0d 00    	call   *0xd694a(%rip)        # ecea0 <memcpy@GLIBC_2.14>
   16556:	43 c6 04 34 00       	movb   $0x0,(%r12,%r14,1)
   1655b:	4c 89 65 00          	mov    %r12,0x0(%rbp)
   1655f:	4c 89 75 08          	mov    %r14,0x8(%rbp)
   16563:	4c 89 7d 10          	mov    %r15,0x10(%rbp)
   16567:	31 c0                	xor    %eax,%eax
   16569:	48 83 c4 08          	add    $0x8,%rsp
   1656d:	5b                   	pop    %rbx
   1656e:	41 5c                	pop    %r12
   16570:	41 5d                	pop    %r13
   16572:	41 5e                	pop    %r14
   16574:	41 5f                	pop    %r15
   16576:	5d                   	pop    %rbp
   16577:	c3                   	ret
   16578:	ff 15 82 69 0d 00    	call   *0xd6982(%rip)        # ecf00 <_DYNAMIC+0x11e8>
   1657e:	0f 0b                	ud2
   16580:	ff 15 6a 5d 0d 00    	call   *0xd5d6a(%rip)        # ec2f0 <_DYNAMIC+0x5d8>

Disassembly of section .fini:
