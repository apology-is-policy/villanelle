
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
 247:	je     267 <vn2_call_lower+0x27>
 249:	mov    rax,QWORD PTR [rdi]
 24c:	cmp    rcx,0x1
 250:	jne    26d <vn2_call_lower+0x2d>
 252:	mov    esi,DWORD PTR [rsi]
 254:	xor    edi,edi
 256:	mov    rcx,rdi
 259:	shl    rcx,0x5
 25d:	cmp    DWORD PTR [rax+rcx*1],esi
 260:	adc    rdi,0x0
 264:	mov    rcx,rdi
 267:	mov    QWORD PTR [rdx],rcx
 26a:	xor    eax,eax
 26c:	ret
 26d:	mov    esi,DWORD PTR [rsi]
 26f:	xor    r8d,r8d
 272:	jmp    28c <vn2_call_lower+0x4c>
 274:	data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 280:	sub    rcx,r9
 283:	mov    r8,rdi
 286:	cmp    rcx,0x1
 28a:	je     256 <vn2_call_lower+0x16>
 28c:	mov    r9,rcx
 28f:	shr    r9,1
 292:	lea    rdi,[r9+r8*1]
 296:	mov    r10,rdi
 299:	shl    r10,0x5
 29d:	cmp    DWORD PTR [rax+r10*1],esi
 2a1:	jb     280 <vn2_call_lower+0x40>
 2a3:	mov    rdi,r8
 2a6:	jmp    280 <vn2_call_lower+0x40>
 2a8:	nop    DWORD PTR [rax+rax*1+0x0]

00000000000002b0 <vn2_call_upper>:
 2b0:	mov    rcx,QWORD PTR [rdi+0x8]
 2b4:	test   rcx,rcx
 2b7:	je     2d7 <vn2_call_upper+0x27>
 2b9:	mov    rax,QWORD PTR [rdi]
 2bc:	cmp    rcx,0x1
 2c0:	jne    2dd <vn2_call_upper+0x2d>
 2c2:	mov    esi,DWORD PTR [rsi]
 2c4:	xor    edi,edi
 2c6:	mov    rcx,rdi
 2c9:	shl    rcx,0x5
 2cd:	cmp    esi,DWORD PTR [rax+rcx*1]
 2d0:	sbb    rdi,0xffffffffffffffff
 2d4:	mov    rcx,rdi
 2d7:	mov    QWORD PTR [rdx],rcx
 2da:	xor    eax,eax
 2dc:	ret
 2dd:	mov    esi,DWORD PTR [rsi]
 2df:	xor    edi,edi
 2e1:	jmp    2f9 <vn2_call_upper+0x49>
 2e3:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 2f0:	sub    rcx,r8
 2f3:	cmp    rcx,0x1
 2f7:	je     2c6 <vn2_call_upper+0x16>
 2f9:	mov    r8,rcx
 2fc:	shr    r8,1
 2ff:	lea    r9,[r8+rdi*1]
 303:	mov    r10,r9
 306:	shl    r10,0x5
 30a:	cmp    DWORD PTR [rax+r10*1],esi
 30e:	ja     2f0 <vn2_call_upper+0x40>
 310:	mov    rdi,r9
 313:	jmp    2f0 <vn2_call_upper+0x40>
 315:	data16 cs nop WORD PTR [rax+rax*1+0x0]

0000000000000320 <vn2_call_first>:
 320:	push   r15
 322:	push   r14
 324:	push   rbx
 325:	mov    rax,QWORD PTR [rdi]
 328:	mov    rdi,QWORD PTR [rdi+0x8]
 32c:	mov    r9,rdi
 32f:	test   rdi,rdi
 332:	je     34f <vn2_call_first+0x2f>
 334:	cmp    rdi,0x1
 338:	jne    375 <vn2_call_first+0x55>
 33a:	mov    r10d,DWORD PTR [rsi]
 33d:	xor    r9d,r9d
 340:	mov    r11,r9
 343:	shl    r11,0x5
 347:	cmp    DWORD PTR [rax+r11*1],r10d
 34b:	adc    r9,0x0
 34f:	cmp    r9,rdi
 352:	je     3ab <vn2_call_first+0x8b>
 354:	mov    rdi,r9
 357:	shl    rdi,0x5
 35b:	mov    r10d,DWORD PTR [rax+rdi*1]
 35f:	cmp    r10d,DWORD PTR [rsi]
 362:	jne    3a8 <vn2_call_first+0x88>
 364:	add    rax,rdi
 367:	mov    QWORD PTR [rdx],r9
 36a:	mov    QWORD PTR [rcx],rax
 36d:	xor    eax,eax
 36f:	pop    rbx
 370:	pop    r14
 372:	pop    r15
 374:	ret
 375:	mov    r10d,DWORD PTR [rsi]
 378:	xor    ebx,ebx
 37a:	mov    r11,rdi
 37d:	jmp    38c <vn2_call_first+0x6c>
 37f:	nop
 380:	sub    r11,r14
 383:	mov    rbx,r9
 386:	cmp    r11,0x1
 38a:	je     340 <vn2_call_first+0x20>
 38c:	mov    r14,r11
 38f:	shr    r14,1
 392:	lea    r9,[r14+rbx*1]
 396:	mov    r15,r9
 399:	shl    r15,0x5
 39d:	cmp    DWORD PTR [rax+r15*1],r10d
 3a1:	jb     380 <vn2_call_first+0x60>
 3a3:	mov    r9,rbx
 3a6:	jmp    380 <vn2_call_first+0x60>
 3a8:	mov    rdi,r9
 3ab:	mov    QWORD PTR [r8],rdi
 3ae:	mov    eax,0x1
 3b3:	pop    rbx
 3b4:	pop    r14
 3b6:	pop    r15
 3b8:	ret
 3b9:	nop    DWORD PTR [rax+0x0]

00000000000003c0 <vn2_call_ordering__comparator_27e8_ascending_27e9__2e_compare>:
 3c0:	mov    ecx,DWORD PTR [rsi]
 3c2:	mov    edx,DWORD PTR [rdx]
 3c4:	xor    esi,esi
 3c6:	cmp    ecx,edx
 3c8:	setne  sil
 3cc:	inc    esi
 3ce:	xor    eax,eax
 3d0:	cmp    ecx,edx
 3d2:	cmovae eax,esi
 3d5:	ret
 3d6:	cs nop WORD PTR [rax+rax*1+0x0]

00000000000003e0 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_>:
 3e0:	mov    rsi,QWORD PTR [rdi+0x8]
 3e4:	test   rsi,rsi
 3e7:	je     407 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x27>
 3e9:	mov    rax,QWORD PTR [rdi]
 3ec:	cmp    rsi,0x1
 3f0:	jne    40d <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x2d>
 3f2:	mov    edx,DWORD PTR [rdx]
 3f4:	xor    edi,edi
 3f6:	mov    rsi,rdi
 3f9:	shl    rsi,0x5
 3fd:	cmp    DWORD PTR [rax+rsi*1],edx
 400:	adc    rdi,0x0
 404:	mov    rsi,rdi
 407:	mov    QWORD PTR [rcx],rsi
 40a:	xor    eax,eax
 40c:	ret
 40d:	mov    edx,DWORD PTR [rdx]
 40f:	xor    r8d,r8d
 412:	jmp    42c <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x4c>
 414:	data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 420:	sub    rsi,r9
 423:	mov    r8,rdi
 426:	cmp    rsi,0x1
 42a:	je     3f6 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x16>
 42c:	mov    r9,rsi
 42f:	shr    r9,1
 432:	lea    rdi,[r9+r8*1]
 436:	mov    r10,rdi
 439:	shl    r10,0x5
 43d:	cmp    DWORD PTR [rax+r10*1],edx
 441:	jb     420 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x40>
 443:	mov    rdi,r8
 446:	jmp    420 <vn2_call_ordered_search__lower_bound_27e8_ascending_27e9_+0x40>
 448:	nop    DWORD PTR [rax+rax*1+0x0]

0000000000000450 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_>:
 450:	mov    rsi,QWORD PTR [rdi+0x8]
 454:	test   rsi,rsi
 457:	je     477 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x27>
 459:	mov    rax,QWORD PTR [rdi]
 45c:	cmp    rsi,0x1
 460:	jne    47d <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x2d>
 462:	mov    edx,DWORD PTR [rdx]
 464:	xor    edi,edi
 466:	mov    rsi,rdi
 469:	shl    rsi,0x5
 46d:	cmp    edx,DWORD PTR [rax+rsi*1]
 470:	sbb    rdi,0xffffffffffffffff
 474:	mov    rsi,rdi
 477:	mov    QWORD PTR [rcx],rsi
 47a:	xor    eax,eax
 47c:	ret
 47d:	mov    edx,DWORD PTR [rdx]
 47f:	xor    edi,edi
 481:	jmp    499 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x49>
 483:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 490:	sub    rsi,r8
 493:	cmp    rsi,0x1
 497:	je     466 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x16>
 499:	mov    r8,rsi
 49c:	shr    r8,1
 49f:	lea    r9,[r8+rdi*1]
 4a3:	mov    r10,r9
 4a6:	shl    r10,0x5
 4aa:	cmp    DWORD PTR [rax+r10*1],edx
 4ae:	ja     490 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x40>
 4b0:	mov    rdi,r9
 4b3:	jmp    490 <vn2_call_ordered_search__upper_bound_27e8_ascending_27e9_+0x40>
 4b5:	data16 cs nop WORD PTR [rax+rax*1+0x0]

00000000000004c0 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_>:
 4c0:	push   r15
 4c2:	push   r14
 4c4:	push   rbx
 4c5:	mov    rax,QWORD PTR [rdi]
 4c8:	mov    rsi,QWORD PTR [rdi+0x8]
 4cc:	mov    rdi,rsi
 4cf:	test   rsi,rsi
 4d2:	je     4ee <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x2e>
 4d4:	cmp    rsi,0x1
 4d8:	jne    519 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x59>
 4da:	mov    r10d,DWORD PTR [rdx]
 4dd:	xor    edi,edi
 4df:	mov    r11,rdi
 4e2:	shl    r11,0x5
 4e6:	cmp    DWORD PTR [rax+r11*1],r10d
 4ea:	adc    rdi,0x0
 4ee:	cmp    rdi,rsi
 4f1:	jne    4f8 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x38>
 4f3:	mov    QWORD PTR [r9],rsi
 4f6:	jmp    55b <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x9b>
 4f8:	mov    rsi,rdi
 4fb:	shl    rsi,0x5
 4ff:	mov    r10d,DWORD PTR [rax+rsi*1]
 503:	cmp    r10d,DWORD PTR [rdx]
 506:	jne    558 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x98>
 508:	add    rax,rsi
 50b:	mov    QWORD PTR [rcx],rdi
 50e:	mov    QWORD PTR [r8],rax
 511:	xor    eax,eax
 513:	pop    rbx
 514:	pop    r14
 516:	pop    r15
 518:	ret
 519:	mov    r10d,DWORD PTR [rdx]
 51c:	xor    ebx,ebx
 51e:	mov    r11,rsi
 521:	jmp    53c <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x7c>
 523:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 530:	sub    r11,r14
 533:	mov    rbx,rdi
 536:	cmp    r11,0x1
 53a:	je     4df <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x1f>
 53c:	mov    r14,r11
 53f:	shr    r14,1
 542:	lea    rdi,[r14+rbx*1]
 546:	mov    r15,rdi
 549:	shl    r15,0x5
 54d:	cmp    DWORD PTR [rax+r15*1],r10d
 551:	jb     530 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x70>
 553:	mov    rdi,rbx
 556:	jmp    530 <vn2_call_ordered_search__first_equal_27e8_ascending_27e9_+0x70>
 558:	mov    QWORD PTR [r9],rdi
 55b:	mov    eax,0x1
 560:	pop    rbx
 561:	pop    r14
 563:	pop    r15
 565:	ret
 566:	cs nop WORD PTR [rax+rax*1+0x0]

0000000000000570 <vn2_call_ordered_search__bound_27e8_ascending_27e9_>:
 570:	mov    r9,QWORD PTR [rdi+0x8]
 574:	test   r9,r9
 577:	je     5b7 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x47>
 579:	mov    rsi,QWORD PTR [rdi]
 57c:	cmp    r9,0x1
 580:	jne    5bd <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x4d>
 582:	mov    eax,DWORD PTR [rdx]
 584:	xor    edx,edx
 586:	mov    rdi,rdx
 589:	shl    rdi,0x5
 58d:	mov    edi,DWORD PTR [rsi+rdi*1]
 590:	xor    r9d,r9d
 593:	cmp    edi,eax
 595:	setne  r9b
 599:	inc    r9d
 59c:	xor    esi,esi
 59e:	cmp    edi,eax
 5a0:	cmovae esi,r9d
 5a4:	test   esi,esi
 5a6:	je     5b1 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x41>
 5a8:	cmp    esi,0x1
 5ab:	jne    5b4 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x44>
 5ad:	test   cl,cl
 5af:	je     5b4 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x44>
 5b1:	inc    rdx
 5b4:	mov    r9,rdx
 5b7:	mov    QWORD PTR [r8],r9
 5ba:	xor    eax,eax
 5bc:	ret
 5bd:	mov    eax,DWORD PTR [rdx]
 5bf:	test   cl,cl
 5c1:	je     5f5 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x85>
 5c3:	xor    edx,edx
 5c5:	jmp    5d9 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x69>
 5c7:	nop    WORD PTR [rax+rax*1+0x0]
 5d0:	sub    r9,rdi
 5d3:	cmp    r9,0x1
 5d7:	je     586 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x16>
 5d9:	mov    rdi,r9
 5dc:	shr    rdi,1
 5df:	lea    r10,[rdi+rdx*1]
 5e3:	mov    r11,r10
 5e6:	shl    r11,0x5
 5ea:	cmp    DWORD PTR [rsi+r11*1],eax
 5ee:	ja     5d0 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x60>
 5f0:	mov    rdx,r10
 5f3:	jmp    5d0 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x60>
 5f5:	xor    edi,edi
 5f7:	jmp    610 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0xa0>
 5f9:	nop    DWORD PTR [rax+0x0]
 600:	sub    r9,r10
 603:	mov    rdi,rdx
 606:	cmp    r9,0x1
 60a:	je     586 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x16>
 610:	mov    r10,r9
 613:	shr    r10,1
 616:	lea    rdx,[r10+rdi*1]
 61a:	mov    r11,rdx
 61d:	shl    r11,0x5
 621:	cmp    DWORD PTR [rsi+r11*1],eax
 625:	jb     600 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x90>
 627:	mov    rdx,rdi
 62a:	jmp    600 <vn2_call_ordered_search__bound_27e8_ascending_27e9_+0x90>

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
