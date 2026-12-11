0000000000001210 <vn2_ctrl_12>:
    1210:	55                   	push   %rbp
    1211:	41 57                	push   %r15
    1213:	41 56                	push   %r14
    1215:	41 55                	push   %r13
    1217:	41 54                	push   %r12
    1219:	53                   	push   %rbx
    121a:	48 83 ec 38          	sub    $0x38,%rsp
    121e:	4d 89 cc             	mov    %r9,%r12
    1221:	4d 89 c1             	mov    %r8,%r9
    1224:	49 29 c9             	sub    %rcx,%r9
    1227:	0f 84 6c 02 00 00    	je     1499 <vn2_ctrl_12+0x289>
    122d:	49 89 fd             	mov    %rdi,%r13
    1230:	4c 89 e7             	mov    %r12,%rdi
    1233:	4c 29 c7             	sub    %r8,%rdi
    1236:	0f 84 5d 02 00 00    	je     1499 <vn2_ctrl_12+0x289>
    123c:	48 89 cb             	mov    %rcx,%rbx
    123f:	4c 8b 7c 24 70       	mov    0x70(%rsp),%r15
    1244:	48 8b 4a 10          	mov    0x10(%rdx),%rcx
    1248:	48 85 c9             	test   %rcx,%rcx
    124b:	4c 89 4c 24 10       	mov    %r9,0x10(%rsp)
    1250:	48 89 7c 24 20       	mov    %rdi,0x20(%rsp)
    1255:	78 40                	js     1297 <vn2_ctrl_12+0x87>
    1257:	48 89 f5             	mov    %rsi,%rbp
    125a:	48 d1 ed             	shr    $1,%rbp
    125d:	48 39 e9             	cmp    %rbp,%rcx
    1260:	0f 83 b0 00 00 00    	jae    1316 <vn2_ctrl_12+0x106>
    1266:	48 c1 ee 3c          	shr    $0x3c,%rsi
    126a:	0f 85 64 02 00 00    	jne    14d4 <vn2_ctrl_12+0x2c4>
    1270:	4c 89 44 24 18       	mov    %r8,0x18(%rsp)
    1275:	48 89 ee             	mov    %rbp,%rsi
    1278:	48 c1 e6 05          	shl    $0x5,%rsi
    127c:	48 85 c9             	test   %rcx,%rcx
    127f:	48 89 54 24 08       	mov    %rdx,0x8(%rsp)
    1284:	0f 84 91 00 00 00    	je     131b <vn2_ctrl_12+0x10b>
    128a:	48 8b 3a             	mov    (%rdx),%rdi
    128d:	e8 00 00 00 00       	call   1292 <vn2_ctrl_12+0x82>
			128e: R_X86_64_PLT32	realloc-0x4
    1292:	e9 8c 00 00 00       	jmp    1323 <vn2_ctrl_12+0x113>
    1297:	48 89 54 24 08       	mov    %rdx,0x8(%rsp)
    129c:	48 8b 44 24 08       	mov    0x8(%rsp),%rax
    12a1:	48 8b 00             	mov    (%rax),%rax
    12a4:	48 8b 54 24 08       	mov    0x8(%rsp),%rdx
    12a9:	4c 8b 52 08          	mov    0x8(%rdx),%r10
    12ad:	4c 89 54 24 28       	mov    %r10,0x28(%rsp)
    12b2:	b2 3f                	mov    $0x3f,%dl
    12b4:	c4 e2 e8 f5 e9       	bzhi   %rdx,%rcx,%rbp
    12b9:	48 c1 e1 05          	shl    $0x5,%rcx
    12bd:	49 89 c6             	mov    %rax,%r14
    12c0:	49 29 ce             	sub    %rcx,%r14
    12c3:	4c 89 d2             	mov    %r10,%rdx
    12c6:	48 c1 e2 05          	shl    $0x5,%rdx
    12ca:	4c 89 f7             	mov    %r14,%rdi
    12cd:	48 89 74 24 30       	mov    %rsi,0x30(%rsp)
    12d2:	48 89 c6             	mov    %rax,%rsi
    12d5:	4c 89 44 24 18       	mov    %r8,0x18(%rsp)
    12da:	e8 00 00 00 00       	call   12df <vn2_ctrl_12+0xcf>
			12db: R_X86_64_PLT32	memmove-0x4
    12df:	48 8b 54 24 08       	mov    0x8(%rsp),%rdx
    12e4:	4c 8b 44 24 18       	mov    0x18(%rsp),%r8
    12e9:	48 8b 7c 24 20       	mov    0x20(%rsp),%rdi
    12ee:	4c 8b 4c 24 10       	mov    0x10(%rsp),%r9
    12f3:	48 8b 74 24 30       	mov    0x30(%rsp),%rsi
    12f8:	48 03 6c 24 28       	add    0x28(%rsp),%rbp
    12fd:	4c 89 32             	mov    %r14,(%rdx)
    1300:	48 89 6a 10          	mov    %rbp,0x10(%rdx)
    1304:	48 89 e9             	mov    %rbp,%rcx
    1307:	48 89 f5             	mov    %rsi,%rbp
    130a:	48 d1 ed             	shr    $1,%rbp
    130d:	48 39 e9             	cmp    %rbp,%rcx
    1310:	0f 82 50 ff ff ff    	jb     1266 <vn2_ctrl_12+0x56>
    1316:	4c 8b 32             	mov    (%rdx),%r14
    1319:	eb 2f                	jmp    134a <vn2_ctrl_12+0x13a>
    131b:	48 89 f7             	mov    %rsi,%rdi
    131e:	e8 00 00 00 00       	call   1323 <vn2_ctrl_12+0x113>
			131f: R_X86_64_PLT32	malloc-0x4
    1323:	49 89 c6             	mov    %rax,%r14
    1326:	48 85 c0             	test   %rax,%rax
    1329:	4c 8b 4c 24 10       	mov    0x10(%rsp),%r9
    132e:	48 8b 7c 24 20       	mov    0x20(%rsp),%rdi
    1333:	4c 8b 44 24 18       	mov    0x18(%rsp),%r8
    1338:	0f 84 96 01 00 00    	je     14d4 <vn2_ctrl_12+0x2c4>
    133e:	48 8b 44 24 08       	mov    0x8(%rsp),%rax
    1343:	4c 89 30             	mov    %r14,(%rax)
    1346:	48 89 68 10          	mov    %rbp,0x10(%rax)
    134a:	48 c1 e3 05          	shl    $0x5,%rbx
    134e:	4c 01 eb             	add    %r13,%rbx
    1351:	49 c1 e0 05          	shl    $0x5,%r8
    1355:	4b 8d 6c 05 00       	lea    0x0(%r13,%r8,1),%rbp
    135a:	49 c1 e4 05          	shl    $0x5,%r12
    135e:	49 39 f9             	cmp    %rdi,%r9
    1361:	0f 86 ae 00 00 00    	jbe    1415 <vn2_ctrl_12+0x205>
    1367:	48 89 fa             	mov    %rdi,%rdx
    136a:	48 c1 e2 05          	shl    $0x5,%rdx
    136e:	4c 89 f7             	mov    %r14,%rdi
    1371:	48 89 ee             	mov    %rbp,%rsi
    1374:	4d 89 c5             	mov    %r8,%r13
    1377:	e8 00 00 00 00       	call   137c <vn2_ctrl_12+0x16c>
			1378: R_X86_64_PLT32	memcpy-0x4
    137c:	48 8b 7c 24 20       	mov    0x20(%rsp),%rdi
    1381:	48 85 ff             	test   %rdi,%rdi
    1384:	0f 84 0f 01 00 00    	je     1499 <vn2_ctrl_12+0x289>
    138a:	4d 29 ec             	sub    %r13,%r12
    138d:	49 83 c4 e0          	add    $0xffffffffffffffe0,%r12
    1391:	eb 25                	jmp    13b8 <vn2_ctrl_12+0x1a8>
    1393:	66 66 66 66 2e 0f 1f 	data16 data16 data16 cs nopw 0x0(%rax,%rax,1)
    139a:	84 00 00 00 00 00 
    13a0:	c5 fc 10 00          	vmovups (%rax),%ymm0
    13a4:	c4 a1 7c 11 44 25 00 	vmovups %ymm0,0x0(%rbp,%r12,1)
    13ab:	49 83 c4 e0          	add    $0xffffffffffffffe0,%r12
    13af:	48 85 ff             	test   %rdi,%rdi
    13b2:	0f 84 e1 00 00 00    	je     1499 <vn2_ctrl_12+0x289>
    13b8:	48 89 fa             	mov    %rdi,%rdx
    13bb:	48 39 dd             	cmp    %rbx,%rbp
    13be:	0f 84 e7 00 00 00    	je     14ab <vn2_ctrl_12+0x29b>
    13c4:	48 8d 7a ff          	lea    -0x1(%rdx),%rdi
    13c8:	48 89 f8             	mov    %rdi,%rax
    13cb:	48 c1 e0 05          	shl    $0x5,%rax
    13cf:	4c 01 f0             	add    %r14,%rax
    13d2:	eb 2c                	jmp    1400 <vn2_ctrl_12+0x1f0>
    13d4:	66 66 66 2e 0f 1f 84 	data16 data16 cs nopw 0x0(%rax,%rax,1)
    13db:	00 00 00 00 00 
    13e0:	39 f1                	cmp    %esi,%ecx
    13e2:	72 bc                	jb     13a0 <vn2_ctrl_12+0x190>
    13e4:	48 8d 4d e0          	lea    -0x20(%rbp),%rcx
    13e8:	4c 01 e5             	add    %r12,%rbp
    13eb:	c5 fc 10 01          	vmovups (%rcx),%ymm0
    13ef:	c5 fc 11 45 00       	vmovups %ymm0,0x0(%rbp)
    13f4:	48 89 cd             	mov    %rcx,%rbp
    13f7:	48 39 d9             	cmp    %rbx,%rcx
    13fa:	0f 84 ab 00 00 00    	je     14ab <vn2_ctrl_12+0x29b>
    1400:	8b 4d e0             	mov    -0x20(%rbp),%ecx
    1403:	8b 30                	mov    (%rax),%esi
    1405:	39 f1                	cmp    %esi,%ecx
    1407:	74 97                	je     13a0 <vn2_ctrl_12+0x190>
    1409:	41 80 3f 00          	cmpb   $0x0,(%r15)
    140d:	74 d1                	je     13e0 <vn2_ctrl_12+0x1d0>
    140f:	39 f1                	cmp    %esi,%ecx
    1411:	76 d1                	jbe    13e4 <vn2_ctrl_12+0x1d4>
    1413:	eb 8b                	jmp    13a0 <vn2_ctrl_12+0x190>
    1415:	48 8b 54 24 10       	mov    0x10(%rsp),%rdx
    141a:	48 c1 e2 05          	shl    $0x5,%rdx
    141e:	4c 89 f7             	mov    %r14,%rdi
    1421:	48 89 de             	mov    %rbx,%rsi
    1424:	e8 00 00 00 00       	call   1429 <vn2_ctrl_12+0x219>
			1425: R_X86_64_PLT32	memcpy-0x4
    1429:	48 8b 54 24 10       	mov    0x10(%rsp),%rdx
    142e:	48 85 d2             	test   %rdx,%rdx
    1431:	74 66                	je     1499 <vn2_ctrl_12+0x289>
    1433:	4d 01 e5             	add    %r12,%r13
    1436:	4c 39 ed             	cmp    %r13,%rbp
    1439:	75 22                	jne    145d <vn2_ctrl_12+0x24d>
    143b:	eb 77                	jmp    14b4 <vn2_ctrl_12+0x2a4>
    143d:	0f 1f 00             	nopl   (%rax)
    1440:	48 8d 7b 20          	lea    0x20(%rbx),%rdi
    1444:	39 c8                	cmp    %ecx,%eax
    1446:	77 3c                	ja     1484 <vn2_ctrl_12+0x274>
    1448:	c5 fc 10 45 00       	vmovups 0x0(%rbp),%ymm0
    144d:	c5 fc 11 03          	vmovups %ymm0,(%rbx)
    1451:	48 83 c5 20          	add    $0x20,%rbp
    1455:	48 89 fb             	mov    %rdi,%rbx
    1458:	4c 39 ed             	cmp    %r13,%rbp
    145b:	74 5a                	je     14b7 <vn2_ctrl_12+0x2a7>
    145d:	41 8b 06             	mov    (%r14),%eax
    1460:	8b 4d 00             	mov    0x0(%rbp),%ecx
    1463:	39 c8                	cmp    %ecx,%eax
    1465:	74 19                	je     1480 <vn2_ctrl_12+0x270>
    1467:	41 80 3f 00          	cmpb   $0x0,(%r15)
    146b:	75 d3                	jne    1440 <vn2_ctrl_12+0x230>
    146d:	39 c8                	cmp    %ecx,%eax
    146f:	72 0f                	jb     1480 <vn2_ctrl_12+0x270>
    1471:	48 8d 7b 20          	lea    0x20(%rbx),%rdi
    1475:	eb d1                	jmp    1448 <vn2_ctrl_12+0x238>
    1477:	66 0f 1f 84 00 00 00 	nopw   0x0(%rax,%rax,1)
    147e:	00 00 
    1480:	48 8d 7b 20          	lea    0x20(%rbx),%rdi
    1484:	c4 c1 7c 10 06       	vmovups (%r14),%ymm0
    1489:	c5 fc 11 03          	vmovups %ymm0,(%rbx)
    148d:	49 83 c6 20          	add    $0x20,%r14
    1491:	48 89 fb             	mov    %rdi,%rbx
    1494:	48 ff ca             	dec    %rdx
    1497:	75 9d                	jne    1436 <vn2_ctrl_12+0x226>
    1499:	48 83 c4 38          	add    $0x38,%rsp
    149d:	5b                   	pop    %rbx
    149e:	41 5c                	pop    %r12
    14a0:	41 5d                	pop    %r13
    14a2:	41 5e                	pop    %r14
    14a4:	41 5f                	pop    %r15
    14a6:	5d                   	pop    %rbp
    14a7:	c5 f8 77             	vzeroupper
    14aa:	c3                   	ret
    14ab:	48 c1 e2 05          	shl    $0x5,%rdx
    14af:	48 89 df             	mov    %rbx,%rdi
    14b2:	eb 07                	jmp    14bb <vn2_ctrl_12+0x2ab>
    14b4:	48 89 df             	mov    %rbx,%rdi
    14b7:	48 c1 e2 05          	shl    $0x5,%rdx
    14bb:	4c 89 f6             	mov    %r14,%rsi
    14be:	48 83 c4 38          	add    $0x38,%rsp
    14c2:	5b                   	pop    %rbx
    14c3:	41 5c                	pop    %r12
    14c5:	41 5d                	pop    %r13
    14c7:	41 5e                	pop    %r14
    14c9:	41 5f                	pop    %r15
    14cb:	5d                   	pop    %rbp
    14cc:	c5 f8 77             	vzeroupper
    14cf:	e9 00 00 00 00       	jmp    14d4 <vn2_ctrl_12+0x2c4>
			14d0: R_X86_64_PLT32	memcpy-0x4
    14d4:	0f 0b                	ud2
    14d6:	66 2e 0f 1f 84 00 00 	cs nopw 0x0(%rax,%rax,1)
    14dd:	00 00 00 

00000000000014e0 <vn2_call_ordering__merge_adjacent_27e8_direction_27e9_>:
    14e0:	50                   	push   %rax
    14e1:	4c 89 c0             	mov    %r8,%rax
    14e4:	49 89 c8             	mov    %rcx,%r8
    14e7:	48 89 d1             	mov    %rdx,%rcx
    14ea:	48 89 f2             	mov    %rsi,%rdx
    14ed:	4c 8b 17             	mov    (%rdi),%r10
    14f0:	48 8b 77 08          	mov    0x8(%rdi),%rsi
    14f4:	4c 89 0c 24          	mov    %r9,(%rsp)
    14f8:	4c 89 d7             	mov    %r10,%rdi
    14fb:	49 89 c1             	mov    %rax,%r9
    14fe:	e8 0d fd ff ff       	call   1210 <vn2_ctrl_12>
    1503:	31 c0                	xor    %eax,%eax
    1505:	59                   	pop    %rcx
    1506:	c3                   	ret
    1507:	66 0f 1f 84 00 00 00 	nopw   0x0(%rax,%rax,1)
    150e:	00 00 
