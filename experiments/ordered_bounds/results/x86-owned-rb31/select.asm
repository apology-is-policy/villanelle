
experiments/ordered_bounds/owned_probe/module.o:     file format elf64-x86-64


Disassembly of section .text:

0000000000000000 <vn2_call_powersort_schedule__schedule_step>:
   0:	mov    eax,0x3
   5:	cmp    rcx,0x40
   9:	ja     c0 <vn2_call_powersort_schedule__schedule_step+0xc0>
   f:	push   r15
  11:	push   r14
  13:	push   r12
  15:	push   rbx
  16:	push   rax
  17:	mov    rbx,QWORD PTR [rdi+0x8]
  1b:	test   rbx,rbx
  1e:	jne    29 <vn2_call_powersort_schedule__schedule_step+0x29>
  20:	test   rsi,rsi
  23:	jne    b5 <vn2_call_powersort_schedule__schedule_step+0xb5>
  29:	mov    r10,rbx
  2c:	or     r10,rcx
  2f:	je     6c <vn2_call_powersort_schedule__schedule_step+0x6c>
  31:	test   rbx,rbx
  34:	je     73 <vn2_call_powersort_schedule__schedule_step+0x73>
  36:	lea    r11,[rbx-0x1]
  3a:	mov    r10,QWORD PTR [rdi]
  3d:	mov    r15,r11
  40:	shl    r15,0x4
  44:	mov    r14,QWORD PTR [r10+r15*1]
  48:	cmp    r14,rsi
  4b:	jae    b5 <vn2_call_powersort_schedule__schedule_step+0xb5>
  4d:	cmp    QWORD PTR [r10+r15*1+0x8],rcx
  52:	je     b5 <vn2_call_powersort_schedule__schedule_step+0xb5>
  54:	jbe    90 <vn2_call_powersort_schedule__schedule_step+0x90>
  56:	mov    QWORD PTR [rdi+0x8],r11
  5a:	mov    QWORD PTR [r8],r14
  5d:	mov    rax,QWORD PTR [rsp+0x30]
  62:	mov    QWORD PTR [r9],rsi
  65:	mov    QWORD PTR [rax],rdx
  68:	xor    eax,eax
  6a:	jmp    b5 <vn2_call_powersort_schedule__schedule_step+0xb5>
  6c:	mov    eax,0x2
  71:	jmp    b5 <vn2_call_powersort_schedule__schedule_step+0xb5>
  73:	mov    rax,QWORD PTR [rdi]
  76:	mov    rdx,QWORD PTR [rdi+0x10]
  7a:	test   rdx,rdx
  7d:	jle    c1 <vn2_call_powersort_schedule__schedule_step+0xc1>
  7f:	mov    QWORD PTR [rax],rsi
  82:	mov    QWORD PTR [rax+0x8],rcx
  86:	mov    QWORD PTR [rdi+0x8],0x1
  8e:	jmp    b0 <vn2_call_powersort_schedule__schedule_step+0xb0>
  90:	mov    rdx,QWORD PTR [rdi+0x10]
  94:	cmp    rbx,rdx
  97:	jge    e6 <vn2_call_powersort_schedule__schedule_step+0xe6>
  99:	mov    rax,rbx
  9c:	shl    rax,0x4
  a0:	mov    QWORD PTR [r10+rax*1],rsi
  a4:	mov    QWORD PTR [r10+rax*1+0x8],rcx
  a9:	inc    rbx
  ac:	mov    QWORD PTR [rdi+0x8],rbx
  b0:	mov    eax,0x1
  b5:	add    rsp,0x8
  b9:	pop    rbx
  ba:	pop    r12
  bc:	pop    r14
  be:	pop    r15
  c0:	ret
  c1:	mov    rbx,rdi
  c4:	mov    rdi,rax
  c7:	mov    r14,rsi
  ca:	xor    esi,esi
  cc:	mov    r15,rcx
  cf:	call   d4 <vn2_call_powersort_schedule__schedule_step+0xd4>
  d4:	mov    rcx,r15
  d7:	mov    rsi,r14
  da:	mov    rdi,rbx
  dd:	mov    QWORD PTR [rbx],rax
  e0:	mov    QWORD PTR [rbx+0x10],rdx
  e4:	jmp    7f <vn2_call_powersort_schedule__schedule_step+0x7f>
  e6:	mov    r14,rdi
  e9:	mov    rdi,r10
  ec:	mov    r15,rsi
  ef:	mov    rsi,rbx
  f2:	mov    r12,rcx
  f5:	call   fa <vn2_call_powersort_schedule__schedule_step+0xfa>
  fa:	mov    rcx,r12
  fd:	mov    rsi,r15
 100:	mov    rdi,r14
 103:	mov    r10,rax
 106:	mov    QWORD PTR [r14],rax
 109:	mov    QWORD PTR [r14+0x10],rdx
 10d:	jmp    99 <vn2_call_powersort_schedule__schedule_step+0x99>
 10f:	nop

0000000000000110 <vn2_call_ordering__boundary_depth>:
 110:	mov    eax,0x2
 115:	mov    r8,rdi
 118:	mov    r9,rdx
 11b:	sub    r9,rdi
 11e:	sub    r8,r9
 121:	jb     147 <vn2_call_ordering__boundary_depth+0x37>
 123:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 130:	add    rsi,rsi
 133:	sub    rsi,rdx
 136:	mov    rdi,r8
 139:	inc    rax
 13c:	mov    r9,rdx
 13f:	sub    r9,rdi
 142:	sub    r8,r9
 145:	jae    130 <vn2_call_ordering__boundary_depth+0x20>
 147:	mov    r8,rdx
 14a:	sub    r8,rsi
 14d:	cmp    rsi,r8
 150:	jae    15d <vn2_call_ordering__boundary_depth+0x4d>
 152:	add    rsi,rsi
 155:	add    rdi,rdi
 158:	mov    r8,rdi
 15b:	jmp    139 <vn2_call_ordering__boundary_depth+0x29>
 15d:	mov    QWORD PTR [rcx],rax
 160:	xor    eax,eax
 162:	ret
 163:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]

0000000000000170 <vn2_call_ordering__boundary_power>:
 170:	mov    r10,rcx
 173:	sub    r10,rsi
 176:	mov    r9,rdi
 179:	sub    r9,r10
 17c:	jae    1dd <vn2_call_ordering__boundary_power+0x6d>
 17e:	mov    eax,0x1
 183:	cmp    rdx,r10
 186:	jae    22d <vn2_call_ordering__boundary_power+0xbd>
 18c:	add    rdi,rsi
 18f:	add    rdx,rsi
 192:	mov    eax,0x2
 197:	mov    rsi,rdi
 19a:	mov    r9,rcx
 19d:	sub    r9,rdi
 1a0:	sub    rsi,r9
 1a3:	jb     1c7 <vn2_call_ordering__boundary_power+0x57>
 1a5:	data16 cs nop WORD PTR [rax+rax*1+0x0]
 1b0:	add    rdx,rdx
 1b3:	sub    rdx,rcx
 1b6:	mov    rdi,rsi
 1b9:	inc    rax
 1bc:	mov    r9,rcx
 1bf:	sub    r9,rdi
 1c2:	sub    rsi,r9
 1c5:	jae    1b0 <vn2_call_ordering__boundary_power+0x40>
 1c7:	mov    rsi,rcx
 1ca:	sub    rsi,rdx
 1cd:	cmp    rdx,rsi
 1d0:	jae    22d <vn2_call_ordering__boundary_power+0xbd>
 1d2:	add    rdx,rdx
 1d5:	add    rdi,rdi
 1d8:	mov    rsi,rdi
 1db:	jmp    1b9 <vn2_call_ordering__boundary_power+0x49>
 1dd:	sub    rdx,r10
 1e0:	mov    eax,0x2
 1e5:	mov    rsi,r9
 1e8:	mov    rdi,rcx
 1eb:	sub    rdi,r9
 1ee:	sub    rsi,rdi
 1f1:	jb     217 <vn2_call_ordering__boundary_power+0xa7>
 1f3:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 200:	add    rdx,rdx
 203:	sub    rdx,rcx
 206:	mov    r9,rsi
 209:	inc    rax
 20c:	mov    rdi,rcx
 20f:	sub    rdi,r9
 212:	sub    rsi,rdi
 215:	jae    200 <vn2_call_ordering__boundary_power+0x90>
 217:	mov    rsi,rcx
 21a:	sub    rsi,rdx
 21d:	cmp    rdx,rsi
 220:	jae    22d <vn2_call_ordering__boundary_power+0xbd>
 222:	add    rdx,rdx
 225:	add    r9,r9
 228:	mov    rsi,r9
 22b:	jmp    209 <vn2_call_ordering__boundary_power+0x99>
 22d:	mov    QWORD PTR [r8],rax
 230:	xor    eax,eax
 232:	ret
 233:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]

0000000000000240 <vn2_call_lower>:
 240:	mov    rcx,QWORD PTR [rdi+0x8]
 244:	test   rcx,rcx
 247:	je     295 <vn2_call_lower+0x55>
 249:	mov    rax,QWORD PTR [rdi]
 24c:	cmp    rcx,0x1
 250:	jne    258 <vn2_call_lower+0x18>
 252:	mov    esi,DWORD PTR [rsi]
 254:	xor    edi,edi
 256:	jmp    284 <vn2_call_lower+0x44>
 258:	mov    esi,DWORD PTR [rsi]
 25a:	xor    edi,edi
 25c:	nop    DWORD PTR [rax+0x0]
 260:	mov    r8,rdi
 263:	mov    r9,rcx
 266:	shr    r9,1
 269:	add    rdi,r9
 26c:	mov    r10,rdi
 26f:	shl    r10,0x5
 273:	cmp    DWORD PTR [rax+r10*1],esi
 277:	cmovae rdi,r8
 27b:	sub    rcx,r9
 27e:	cmp    rcx,0x1
 282:	jne    260 <vn2_call_lower+0x20>
 284:	mov    rcx,rdi
 287:	shl    rcx,0x5
 28b:	cmp    DWORD PTR [rax+rcx*1],esi
 28e:	adc    rdi,0x0
 292:	mov    rcx,rdi
 295:	mov    QWORD PTR [rdx],rcx
 298:	xor    eax,eax
 29a:	ret
 29b:	nop    DWORD PTR [rax+rax*1+0x0]

00000000000002a0 <vn2_call_upper>:
 2a0:	mov    rcx,QWORD PTR [rdi+0x8]
 2a4:	test   rcx,rcx
 2a7:	je     2f5 <vn2_call_upper+0x55>
 2a9:	mov    rax,QWORD PTR [rdi]
 2ac:	cmp    rcx,0x1
 2b0:	jne    2b8 <vn2_call_upper+0x18>
 2b2:	mov    esi,DWORD PTR [rsi]
 2b4:	xor    edi,edi
 2b6:	jmp    2e4 <vn2_call_upper+0x44>
 2b8:	mov    esi,DWORD PTR [rsi]
 2ba:	xor    edi,edi
 2bc:	nop    DWORD PTR [rax+0x0]
 2c0:	mov    r8,rdi
 2c3:	mov    r9,rcx
 2c6:	shr    r9,1
 2c9:	add    rdi,r9
 2cc:	mov    r10,rdi
 2cf:	shl    r10,0x5
 2d3:	cmp    DWORD PTR [rax+r10*1],esi
 2d7:	cmova  rdi,r8
 2db:	sub    rcx,r9
 2de:	cmp    rcx,0x1
 2e2:	jne    2c0 <vn2_call_upper+0x20>
 2e4:	mov    rcx,rdi
 2e7:	shl    rcx,0x5
 2eb:	cmp    esi,DWORD PTR [rax+rcx*1]
 2ee:	sbb    rdi,0xffffffffffffffff
 2f2:	mov    rcx,rdi
 2f5:	mov    QWORD PTR [rdx],rcx
 2f8:	xor    eax,eax
 2fa:	ret
 2fb:	nop    DWORD PTR [rax+rax*1+0x0]

0000000000000300 <vn2_call_first>:
 300:	push   r15
 302:	push   r14
 304:	push   rbx
 305:	mov    rax,QWORD PTR [rdi]
 308:	mov    rdi,QWORD PTR [rdi+0x8]
 30c:	mov    r9,rdi
 30f:	test   rdi,rdi
 312:	je     363 <vn2_call_first+0x63>
 314:	cmp    rdi,0x1
 318:	jne    322 <vn2_call_first+0x22>
 31a:	mov    r10d,DWORD PTR [rsi]
 31d:	xor    r9d,r9d
 320:	jmp    354 <vn2_call_first+0x54>
 322:	mov    r10d,DWORD PTR [rsi]
 325:	xor    r9d,r9d
 328:	mov    r11,rdi
 32b:	nop    DWORD PTR [rax+rax*1+0x0]
 330:	mov    rbx,r9
 333:	mov    r14,r11
 336:	shr    r14,1
 339:	add    r9,r14
 33c:	mov    r15,r9
 33f:	shl    r15,0x5
 343:	cmp    DWORD PTR [rax+r15*1],r10d
 347:	cmovae r9,rbx
 34b:	sub    r11,r14
 34e:	cmp    r11,0x1
 352:	jne    330 <vn2_call_first+0x30>
 354:	mov    r11,r9
 357:	shl    r11,0x5
 35b:	cmp    DWORD PTR [rax+r11*1],r10d
 35f:	adc    r9,0x0
 363:	cmp    r9,rdi
 366:	je     38c <vn2_call_first+0x8c>
 368:	mov    rdi,r9
 36b:	shl    rdi,0x5
 36f:	mov    r10d,DWORD PTR [rax+rdi*1]
 373:	cmp    r10d,DWORD PTR [rsi]
 376:	jne    389 <vn2_call_first+0x89>
 378:	add    rax,rdi
 37b:	mov    QWORD PTR [rdx],r9
 37e:	mov    QWORD PTR [rcx],rax
 381:	xor    eax,eax
 383:	pop    rbx
 384:	pop    r14
 386:	pop    r15
 388:	ret
 389:	mov    rdi,r9
 38c:	mov    QWORD PTR [r8],rdi
 38f:	mov    eax,0x1
 394:	pop    rbx
 395:	pop    r14
 397:	pop    r15
 399:	ret
 39a:	nop    WORD PTR [rax+rax*1+0x0]

00000000000003a0 <vn2_call_ordering__comparator_27e8_ascending_27e9__2e_compare>:
 3a0:	mov    ecx,DWORD PTR [rsi]
 3a2:	mov    edx,DWORD PTR [rdx]
 3a4:	xor    esi,esi
 3a6:	cmp    ecx,edx
 3a8:	setne  sil
 3ac:	inc    esi
 3ae:	xor    eax,eax
 3b0:	cmp    ecx,edx
 3b2:	cmovae eax,esi
 3b5:	ret
 3b6:	cs nop WORD PTR [rax+rax*1+0x0]

00000000000003c0 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_>:
 3c0:	mov    rsi,QWORD PTR [rdi+0x8]
 3c4:	test   rsi,rsi
 3c7:	je     415 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x55>
 3c9:	mov    rax,QWORD PTR [rdi]
 3cc:	cmp    rsi,0x1
 3d0:	jne    3d8 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x18>
 3d2:	mov    edx,DWORD PTR [rdx]
 3d4:	xor    edi,edi
 3d6:	jmp    404 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x44>
 3d8:	mov    edx,DWORD PTR [rdx]
 3da:	xor    edi,edi
 3dc:	nop    DWORD PTR [rax+0x0]
 3e0:	mov    r8,rdi
 3e3:	mov    r9,rsi
 3e6:	shr    r9,1
 3e9:	add    rdi,r9
 3ec:	mov    r10,rdi
 3ef:	shl    r10,0x5
 3f3:	cmp    DWORD PTR [rax+r10*1],edx
 3f7:	cmovae rdi,r8
 3fb:	sub    rsi,r9
 3fe:	cmp    rsi,0x1
 402:	jne    3e0 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x20>
 404:	mov    rsi,rdi
 407:	shl    rsi,0x5
 40b:	cmp    DWORD PTR [rax+rsi*1],edx
 40e:	adc    rdi,0x0
 412:	mov    rsi,rdi
 415:	mov    QWORD PTR [rcx],rsi
 418:	xor    eax,eax
 41a:	ret
 41b:	nop    DWORD PTR [rax+rax*1+0x0]

0000000000000420 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_>:
 420:	mov    rsi,QWORD PTR [rdi+0x8]
 424:	test   rsi,rsi
 427:	je     475 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x55>
 429:	mov    rax,QWORD PTR [rdi]
 42c:	cmp    rsi,0x1
 430:	jne    438 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x18>
 432:	mov    edx,DWORD PTR [rdx]
 434:	xor    edi,edi
 436:	jmp    464 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x44>
 438:	mov    edx,DWORD PTR [rdx]
 43a:	xor    edi,edi
 43c:	nop    DWORD PTR [rax+0x0]
 440:	mov    r8,rdi
 443:	mov    r9,rsi
 446:	shr    r9,1
 449:	add    rdi,r9
 44c:	mov    r10,rdi
 44f:	shl    r10,0x5
 453:	cmp    DWORD PTR [rax+r10*1],edx
 457:	cmova  rdi,r8
 45b:	sub    rsi,r9
 45e:	cmp    rsi,0x1
 462:	jne    440 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x20>
 464:	mov    rsi,rdi
 467:	shl    rsi,0x5
 46b:	cmp    edx,DWORD PTR [rax+rsi*1]
 46e:	sbb    rdi,0xffffffffffffffff
 472:	mov    rsi,rdi
 475:	mov    QWORD PTR [rcx],rsi
 478:	xor    eax,eax
 47a:	ret
 47b:	nop    DWORD PTR [rax+rax*1+0x0]

0000000000000480 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_>:
 480:	push   r15
 482:	push   r14
 484:	push   rbx
 485:	mov    rax,QWORD PTR [rdi]
 488:	mov    rsi,QWORD PTR [rdi+0x8]
 48c:	mov    rdi,rsi
 48f:	test   rsi,rsi
 492:	je     4e3 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x63>
 494:	cmp    rsi,0x1
 498:	jne    4a1 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x21>
 49a:	mov    r10d,DWORD PTR [rdx]
 49d:	xor    edi,edi
 49f:	jmp    4d4 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x54>
 4a1:	mov    r10d,DWORD PTR [rdx]
 4a4:	xor    edi,edi
 4a6:	mov    r11,rsi
 4a9:	nop    DWORD PTR [rax+0x0]
 4b0:	mov    rbx,rdi
 4b3:	mov    r14,r11
 4b6:	shr    r14,1
 4b9:	add    rdi,r14
 4bc:	mov    r15,rdi
 4bf:	shl    r15,0x5
 4c3:	cmp    DWORD PTR [rax+r15*1],r10d
 4c7:	cmovae rdi,rbx
 4cb:	sub    r11,r14
 4ce:	cmp    r11,0x1
 4d2:	jne    4b0 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x30>
 4d4:	mov    r11,rdi
 4d7:	shl    r11,0x5
 4db:	cmp    DWORD PTR [rax+r11*1],r10d
 4df:	adc    rdi,0x0
 4e3:	cmp    rdi,rsi
 4e6:	jne    4ed <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x6d>
 4e8:	mov    QWORD PTR [r9],rsi
 4eb:	jmp    511 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x91>
 4ed:	mov    rsi,rdi
 4f0:	shl    rsi,0x5
 4f4:	mov    r10d,DWORD PTR [rax+rsi*1]
 4f8:	cmp    r10d,DWORD PTR [rdx]
 4fb:	jne    50e <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x8e>
 4fd:	add    rax,rsi
 500:	mov    QWORD PTR [rcx],rdi
 503:	mov    QWORD PTR [r8],rax
 506:	xor    eax,eax
 508:	pop    rbx
 509:	pop    r14
 50b:	pop    r15
 50d:	ret
 50e:	mov    QWORD PTR [r9],rdi
 511:	mov    eax,0x1
 516:	pop    rbx
 517:	pop    r14
 519:	pop    r15
 51b:	ret
 51c:	nop    DWORD PTR [rax+0x0]

0000000000000520 <vn2_call_ordered_search__bound_27e8_ascending_27e9_>:
 520:	mov    r9,QWORD PTR [rdi+0x8]
 524:	test   r9,r9
 527:	je     5a1 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x81>
 529:	push   rbx
 52a:	mov    rsi,QWORD PTR [rdi]
 52d:	cmp    r9,0x1
 531:	jne    539 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x19>
 533:	mov    edx,DWORD PTR [rdx]
 535:	xor    eax,eax
 537:	jmp    56f <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x4f>
 539:	mov    edx,DWORD PTR [rdx]
 53b:	xor    eax,eax
 53d:	nop    DWORD PTR [rax]
 540:	mov    rdi,r9
 543:	shr    rdi,1
 546:	lea    r10,[rdi+rax*1]
 54a:	mov    r11,r10
 54d:	shl    r11,0x5
 551:	test   cl,cl
 553:	mov    rbx,rax
 556:	cmovne rbx,r10
 55a:	cmp    DWORD PTR [rsi+r11*1],edx
 55e:	cmove  rax,rbx
 562:	cmovb  rax,r10
 566:	sub    r9,rdi
 569:	cmp    r9,0x1
 56d:	jne    540 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x20>
 56f:	mov    rdi,rax
 572:	shl    rdi,0x5
 576:	mov    edi,DWORD PTR [rsi+rdi*1]
 579:	xor    r9d,r9d
 57c:	cmp    edi,edx
 57e:	setne  r9b
 582:	inc    r9d
 585:	xor    esi,esi
 587:	cmp    edi,edx
 589:	cmovae esi,r9d
 58d:	test   esi,esi
 58f:	pop    rbx
 590:	je     59b <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x7b>
 592:	cmp    esi,0x1
 595:	jne    59e <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x7e>
 597:	test   cl,cl
 599:	je     59e <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x7e>
 59b:	inc    rax
 59e:	mov    r9,rax
 5a1:	mov    QWORD PTR [r8],r9
 5a4:	xor    eax,eax
 5a6:	ret

Disassembly of section .text.unlikely.:

0000000000000000 <vn2_vec_grown>:
   0:	push   r15
   2:	push   r14
   4:	push   r12
   6:	push   rbx
   7:	push   rax
   8:	mov    rbx,rdx
   b:	mov    r14,rsi
   e:	test   rdx,rdx
  11:	jle    60 <vn2_vec_grown+0x60>
  13:	inc    r14
  16:	add    rbx,rbx
  19:	cmp    r14,rbx
  1c:	cmova  rbx,r14
  20:	test   r14,r14
  23:	js     111 <vn2_vec_grown+0x111>
  29:	movabs rax,0xfffffffffffffff
  33:	cmp    rbx,rax
  36:	ja     111 <vn2_vec_grown+0x111>
  3c:	mov    rsi,rbx
  3f:	shl    rsi,0x4
  43:	call   48 <vn2_vec_grown+0x48>
  48:	test   rax,rax
  4b:	je     111 <vn2_vec_grown+0x111>
  51:	mov    rdx,rbx
  54:	add    rsp,0x8
  58:	pop    rbx
  59:	pop    r12
  5b:	pop    r14
  5d:	pop    r15
  5f:	ret
  60:	js     e0 <vn2_vec_grown+0xe0>
  62:	lea    rcx,[r14+r14*1]
  66:	lea    rdx,[r14+0x1]
  6a:	test   r14,r14
  6d:	mov    eax,0x4
  72:	cmovne rax,rcx
  76:	cmp    rdx,rax
  79:	cmova  rax,rdx
  7d:	movabs rbx,0x7fffffffffffffff
  87:	cmp    rax,rbx
  8a:	cmovb  rbx,rax
  8e:	test   rdx,rdx
  91:	js     111 <vn2_vec_grown+0x111>
  93:	movabs rcx,0xfffffffffffffff
  9d:	cmp    rax,rcx
  a0:	ja     111 <vn2_vec_grown+0x111>
  a2:	mov    r15,rdi
  a5:	mov    r12,rbx
  a8:	shl    r12,0x4
  ac:	mov    rdi,r12
  af:	call   b4 <vn2_vec_grown+0xb4>
  b4:	test   r12,r12
  b7:	je     be <vn2_vec_grown+0xbe>
  b9:	test   rax,rax
  bc:	je     111 <vn2_vec_grown+0x111>
  be:	test   r14,r14
  c1:	je     51 <vn2_vec_grown+0x51>
  c3:	shl    r14,0x4
  c7:	mov    rdi,rax
  ca:	mov    rsi,r15
  cd:	mov    rdx,r14
  d0:	mov    r14,rax
  d3:	call   d8 <vn2_vec_grown+0xd8>
  d8:	mov    rax,r14
  db:	jmp    51 <vn2_vec_grown+0x51>
  e0:	mov    al,0x3f
  e2:	bzhi   r12,rbx,rax
  e7:	shl    rbx,0x4
  eb:	mov    r15,rdi
  ee:	sub    r15,rbx
  f1:	mov    rdx,r14
  f4:	shl    rdx,0x4
  f8:	mov    rsi,rdi
  fb:	mov    rdi,r15
  fe:	call   103 <vn2_vec_grown+0x103>
 103:	mov    rax,r15
 106:	add    r12,r14
 109:	mov    rbx,r12
 10c:	jmp    51 <vn2_vec_grown+0x51>
 111:	ud2
