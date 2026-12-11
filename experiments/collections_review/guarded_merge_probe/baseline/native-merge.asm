0000000000001210 <vn2_ctrl_12>:
    1210:	55                   	push   %rbp
    1211:	41 57                	push   %r15
    1213:	41 56                	push   %r14
    1215:	41 55                	push   %r13
    1217:	41 54                	push   %r12
    1219:	53                   	push   %rbx
    121a:	48 83 ec 28          	sub    $0x28,%rsp
    121e:	4d 89 c7             	mov    %r8,%r15
    1221:	49 29 cf             	sub    %rcx,%r15
    1224:	0f 84 3d 02 00 00    	je     1467 <vn2_ctrl_12+0x257>
    122a:	4c 89 cb             	mov    %r9,%rbx
    122d:	4d 89 c5             	mov    %r8,%r13
    1230:	4c 29 c3             	sub    %r8,%rbx
    1233:	0f 84 2e 02 00 00    	je     1467 <vn2_ctrl_12+0x257>
    1239:	49 89 cc             	mov    %rcx,%r12
    123c:	48 8b 44 24 60       	mov    0x60(%rsp),%rax
    1241:	48 89 44 24 20       	mov    %rax,0x20(%rsp)
    1246:	48 8b 4a 10          	mov    0x10(%rdx),%rcx
    124a:	48 85 c9             	test   %rcx,%rcx
    124d:	78 58                	js     12a7 <vn2_ctrl_12+0x97>
    124f:	48 89 f5             	mov    %rsi,%rbp
    1252:	48 d1 ed             	shr    $1,%rbp
    1255:	48 39 e9             	cmp    %rbp,%rcx
    1258:	0f 83 b2 00 00 00    	jae    1310 <vn2_ctrl_12+0x100>
    125e:	48 c1 ee 3c          	shr    $0x3c,%rsi
    1262:	0f 85 2a 02 00 00    	jne    1492 <vn2_ctrl_12+0x282>
    1268:	48 89 7c 24 08       	mov    %rdi,0x8(%rsp)
    126d:	48 89 ee             	mov    %rbp,%rsi
    1270:	48 c1 e6 05          	shl    $0x5,%rsi
    1274:	48 85 c9             	test   %rcx,%rcx
    1277:	48 89 14 24          	mov    %rdx,(%rsp)
    127b:	0f 84 f8 01 00 00    	je     1479 <vn2_ctrl_12+0x269>
    1281:	48 8b 3a             	mov    (%rdx),%rdi
    1284:	e8 00 00 00 00       	call   1289 <vn2_ctrl_12+0x79>
			1285: R_X86_64_PLT32	realloc-0x4
    1289:	49 89 c6             	mov    %rax,%r14
    128c:	48 85 c0             	test   %rax,%rax
    128f:	48 8b 7c 24 08       	mov    0x8(%rsp),%rdi
    1294:	0f 84 f8 01 00 00    	je     1492 <vn2_ctrl_12+0x282>
    129a:	48 8b 04 24          	mov    (%rsp),%rax
    129e:	4c 89 30             	mov    %r14,(%rax)
    12a1:	48 89 68 10          	mov    %rbp,0x10(%rax)
    12a5:	eb 6c                	jmp    1313 <vn2_ctrl_12+0x103>
    12a7:	48 8b 02             	mov    (%rdx),%rax
    12aa:	4c 8b 42 08          	mov    0x8(%rdx),%r8
    12ae:	4c 89 44 24 10       	mov    %r8,0x10(%rsp)
    12b3:	48 89 14 24          	mov    %rdx,(%rsp)
    12b7:	b2 3f                	mov    $0x3f,%dl
    12b9:	c4 e2 e8 f5 e9       	bzhi   %rdx,%rcx,%rbp
    12be:	48 c1 e1 05          	shl    $0x5,%rcx
    12c2:	49 89 c6             	mov    %rax,%r14
    12c5:	49 29 ce             	sub    %rcx,%r14
    12c8:	4c 89 c2             	mov    %r8,%rdx
    12cb:	48 c1 e2 05          	shl    $0x5,%rdx
    12cf:	48 89 7c 24 08       	mov    %rdi,0x8(%rsp)
    12d4:	4c 89 f7             	mov    %r14,%rdi
    12d7:	48 89 74 24 18       	mov    %rsi,0x18(%rsp)
    12dc:	48 89 c6             	mov    %rax,%rsi
    12df:	e8 00 00 00 00       	call   12e4 <vn2_ctrl_12+0xd4>
			12e0: R_X86_64_PLT32	memmove-0x4
    12e4:	48 8b 14 24          	mov    (%rsp),%rdx
    12e8:	48 8b 7c 24 08       	mov    0x8(%rsp),%rdi
    12ed:	48 8b 74 24 18       	mov    0x18(%rsp),%rsi
    12f2:	48 03 6c 24 10       	add    0x10(%rsp),%rbp
    12f7:	4c 89 32             	mov    %r14,(%rdx)
    12fa:	48 89 6a 10          	mov    %rbp,0x10(%rdx)
    12fe:	48 89 e9             	mov    %rbp,%rcx
    1301:	48 89 f5             	mov    %rsi,%rbp
    1304:	48 d1 ed             	shr    $1,%rbp
    1307:	48 39 e9             	cmp    %rbp,%rcx
    130a:	0f 82 4e ff ff ff    	jb     125e <vn2_ctrl_12+0x4e>
    1310:	4c 8b 32             	mov    (%rdx),%r14
    1313:	49 c1 e4 05          	shl    $0x5,%r12
    1317:	49 01 fc             	add    %rdi,%r12
    131a:	49 c1 e5 05          	shl    $0x5,%r13
    131e:	49 01 fd             	add    %rdi,%r13
    1321:	49 39 df             	cmp    %rbx,%r15
    1324:	48 8b 6c 24 20       	mov    0x20(%rsp),%rbp
    1329:	0f 86 96 00 00 00    	jbe    13c5 <vn2_ctrl_12+0x1b5>
    132f:	48 89 da             	mov    %rbx,%rdx
    1332:	48 c1 e2 05          	shl    $0x5,%rdx
    1336:	4c 89 f7             	mov    %r14,%rdi
    1339:	4c 89 ee             	mov    %r13,%rsi
    133c:	e8 00 00 00 00       	call   1341 <vn2_ctrl_12+0x131>
			133d: R_X86_64_PLT32	memcpy-0x4
    1341:	48 85 db             	test   %rbx,%rbx
    1344:	75 2f                	jne    1375 <vn2_ctrl_12+0x165>
    1346:	e9 1c 01 00 00       	jmp    1467 <vn2_ctrl_12+0x257>
    134b:	0f 1f 44 00 00       	nopl   0x0(%rax,%rax,1)
    1350:	c5 fc 10 01          	vmovups (%rcx),%ymm0
    1354:	c5 fc 11 04 07       	vmovups %ymm0,(%rdi,%rax,1)
    1359:	0f b6 c2             	movzbl %dl,%eax
    135c:	89 c1                	mov    %eax,%ecx
    135e:	83 e1 01             	and    $0x1,%ecx
    1361:	f6 d0                	not    %al
    1363:	0f b6 c0             	movzbl %al,%eax
    1366:	83 e0 01             	and    $0x1,%eax
    1369:	49 29 c7             	sub    %rax,%r15
    136c:	48 29 cb             	sub    %rcx,%rbx
    136f:	0f 84 f2 00 00 00    	je     1467 <vn2_ctrl_12+0x257>
    1375:	4c 89 ff             	mov    %r15,%rdi
    1378:	48 c1 e7 05          	shl    $0x5,%rdi
    137c:	4c 01 e7             	add    %r12,%rdi
    137f:	4d 85 ff             	test   %r15,%r15
    1382:	0f 84 0c 01 00 00    	je     1494 <vn2_ctrl_12+0x284>
    1388:	48 8d 43 ff          	lea    -0x1(%rbx),%rax
    138c:	48 c1 e0 05          	shl    $0x5,%rax
    1390:	49 8d 0c 06          	lea    (%r14,%rax,1),%rcx
    1394:	48 8d 77 e0          	lea    -0x20(%rdi),%rsi
    1398:	45 8b 04 06          	mov    (%r14,%rax,1),%r8d
    139c:	b2 01                	mov    $0x1,%dl
    139e:	44 39 47 e0          	cmp    %r8d,-0x20(%rdi)
    13a2:	74 ac                	je     1350 <vn2_ctrl_12+0x140>
    13a4:	0f 97 c2             	seta   %dl
    13a7:	41 0f 92 c0          	setb   %r8b
    13ab:	44 0f b6 ca          	movzbl %dl,%r9d
    13af:	41 0f b6 d0          	movzbl %r8b,%edx
    13b3:	80 7d 00 00          	cmpb   $0x0,0x0(%rbp)
    13b7:	41 0f 45 d1          	cmovne %r9d,%edx
    13bb:	f6 c2 01             	test   $0x1,%dl
    13be:	75 90                	jne    1350 <vn2_ctrl_12+0x140>
    13c0:	48 89 f1             	mov    %rsi,%rcx
    13c3:	eb 8b                	jmp    1350 <vn2_ctrl_12+0x140>
    13c5:	4c 89 fa             	mov    %r15,%rdx
    13c8:	48 c1 e2 05          	shl    $0x5,%rdx
    13cc:	4c 89 f7             	mov    %r14,%rdi
    13cf:	4c 89 e6             	mov    %r12,%rsi
    13d2:	e8 00 00 00 00       	call   13d7 <vn2_ctrl_12+0x1c7>
			13d3: R_X86_64_PLT32	memcpy-0x4
    13d7:	4d 85 ff             	test   %r15,%r15
    13da:	0f 84 87 00 00 00    	je     1467 <vn2_ctrl_12+0x257>
    13e0:	48 89 d8             	mov    %rbx,%rax
    13e3:	4c 89 f9             	mov    %r15,%rcx
    13e6:	eb 28                	jmp    1410 <vn2_ctrl_12+0x200>
    13e8:	0f 1f 84 00 00 00 00 	nopl   0x0(%rax,%rax,1)
    13ef:	00 
    13f0:	c5 fc 10 06          	vmovups (%rsi),%ymm0
    13f4:	c5 fc 11 07          	vmovups %ymm0,(%rdi)
    13f8:	0f b6 d2             	movzbl %dl,%edx
    13fb:	89 d6                	mov    %edx,%esi
    13fd:	83 e6 01             	and    $0x1,%esi
    1400:	f6 d2                	not    %dl
    1402:	0f b6 d2             	movzbl %dl,%edx
    1405:	83 e2 01             	and    $0x1,%edx
    1408:	48 29 d0             	sub    %rdx,%rax
    140b:	48 29 f1             	sub    %rsi,%rcx
    140e:	74 57                	je     1467 <vn2_ctrl_12+0x257>
    1410:	49 89 d8             	mov    %rbx,%r8
    1413:	49 29 c0             	sub    %rax,%r8
    1416:	49 c1 e0 05          	shl    $0x5,%r8
    141a:	4d 01 e8             	add    %r13,%r8
    141d:	48 89 ca             	mov    %rcx,%rdx
    1420:	48 c1 e2 05          	shl    $0x5,%rdx
    1424:	4c 89 c7             	mov    %r8,%rdi
    1427:	48 29 d7             	sub    %rdx,%rdi
    142a:	4c 89 fe             	mov    %r15,%rsi
    142d:	48 29 ce             	sub    %rcx,%rsi
    1430:	48 c1 e6 05          	shl    $0x5,%rsi
    1434:	4c 01 f6             	add    %r14,%rsi
    1437:	48 85 c0             	test   %rax,%rax
    143a:	74 62                	je     149e <vn2_ctrl_12+0x28e>
    143c:	45 8b 08             	mov    (%r8),%r9d
    143f:	b2 01                	mov    $0x1,%dl
    1441:	44 39 0e             	cmp    %r9d,(%rsi)
    1444:	74 aa                	je     13f0 <vn2_ctrl_12+0x1e0>
    1446:	0f 97 c2             	seta   %dl
    1449:	41 0f 92 c1          	setb   %r9b
    144d:	44 0f b6 d2          	movzbl %dl,%r10d
    1451:	41 0f b6 d1          	movzbl %r9b,%edx
    1455:	80 7d 00 00          	cmpb   $0x0,0x0(%rbp)
    1459:	41 0f 45 d2          	cmovne %r10d,%edx
    145d:	f6 c2 01             	test   $0x1,%dl
    1460:	75 8e                	jne    13f0 <vn2_ctrl_12+0x1e0>
    1462:	4c 89 c6             	mov    %r8,%rsi
    1465:	eb 89                	jmp    13f0 <vn2_ctrl_12+0x1e0>
    1467:	48 83 c4 28          	add    $0x28,%rsp
    146b:	5b                   	pop    %rbx
    146c:	41 5c                	pop    %r12
    146e:	41 5d                	pop    %r13
    1470:	41 5e                	pop    %r14
    1472:	41 5f                	pop    %r15
    1474:	5d                   	pop    %rbp
    1475:	c5 f8 77             	vzeroupper
    1478:	c3                   	ret
    1479:	48 89 f7             	mov    %rsi,%rdi
    147c:	e8 00 00 00 00       	call   1481 <vn2_ctrl_12+0x271>
			147d: R_X86_64_PLT32	malloc-0x4
    1481:	49 89 c6             	mov    %rax,%r14
    1484:	48 85 c0             	test   %rax,%rax
    1487:	48 8b 7c 24 08       	mov    0x8(%rsp),%rdi
    148c:	0f 85 08 fe ff ff    	jne    129a <vn2_ctrl_12+0x8a>
    1492:	0f 0b                	ud2
    1494:	48 c1 e3 05          	shl    $0x5,%rbx
    1498:	4c 89 f6             	mov    %r14,%rsi
    149b:	48 89 da             	mov    %rbx,%rdx
    149e:	48 83 c4 28          	add    $0x28,%rsp
    14a2:	5b                   	pop    %rbx
    14a3:	41 5c                	pop    %r12
    14a5:	41 5d                	pop    %r13
    14a7:	41 5e                	pop    %r14
    14a9:	41 5f                	pop    %r15
    14ab:	5d                   	pop    %rbp
    14ac:	c5 f8 77             	vzeroupper
    14af:	e9 00 00 00 00       	jmp    14b4 <vn2_ctrl_12+0x2a4>
			14b0: R_X86_64_PLT32	memcpy-0x4
    14b4:	66 66 66 2e 0f 1f 84 	data16 data16 cs nopw 0x0(%rax,%rax,1)
    14bb:	00 00 00 00 00 

00000000000014c0 <vn2_call_ordering__merge_adjacent_27e8_direction_27e9_>:
    14c0:	50                   	push   %rax
    14c1:	4c 89 c0             	mov    %r8,%rax
    14c4:	49 89 c8             	mov    %rcx,%r8
    14c7:	48 89 d1             	mov    %rdx,%rcx
    14ca:	48 89 f2             	mov    %rsi,%rdx
    14cd:	4c 8b 17             	mov    (%rdi),%r10
    14d0:	48 8b 77 08          	mov    0x8(%rdi),%rsi
    14d4:	4c 89 0c 24          	mov    %r9,(%rsp)
    14d8:	4c 89 d7             	mov    %r10,%rdi
    14db:	49 89 c1             	mov    %rax,%r9
    14de:	e8 2d fd ff ff       	call   1210 <vn2_ctrl_12>
    14e3:	31 c0                	xor    %eax,%eax
    14e5:	59                   	pop    %rcx
    14e6:	c3                   	ret
    14e7:	66 0f 1f 84 00 00 00 	nopw   0x0(%rax,%rax,1)
    14ee:	00 00 
