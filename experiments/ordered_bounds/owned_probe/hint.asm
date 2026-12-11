0000000000000130 <vn2_call_lower>:
 130:	mov    rcx,QWORD PTR [rdi+0x8]
 134:	test   rcx,rcx
 137:	je     185 <vn2_call_lower+0x55>
 139:	mov    rax,QWORD PTR [rdi]
 13c:	cmp    rcx,0x1
 140:	jne    148 <vn2_call_lower+0x18>
 142:	mov    esi,DWORD PTR [rsi]
 144:	xor    edi,edi
 146:	jmp    174 <vn2_call_lower+0x44>
 148:	mov    esi,DWORD PTR [rsi]
 14a:	xor    edi,edi
 14c:	nop    DWORD PTR [rax+0x0]
 150:	mov    r8,rdi
 153:	mov    r9,rcx
 156:	shr    r9,1
 159:	add    rdi,r9
 15c:	mov    r10,rdi
 15f:	shl    r10,0x5
 163:	cmp    DWORD PTR [rax+r10*1],esi
 167:	cmovae rdi,r8
 16b:	sub    rcx,r9
 16e:	cmp    rcx,0x1
 172:	jne    150 <vn2_call_lower+0x20>
 174:	mov    rcx,rdi
 177:	shl    rcx,0x5
 17b:	cmp    DWORD PTR [rax+rcx*1],esi
 17e:	adc    rdi,0x0
 182:	mov    rcx,rdi
 185:	mov    QWORD PTR [rdx],rcx
 188:	xor    eax,eax
 18a:	ret
 18b:	nop    DWORD PTR [rax+rax*1+0x0]
0000000000000190 <vn2_call_upper>:
 190:	mov    rcx,QWORD PTR [rdi+0x8]
 194:	test   rcx,rcx
 197:	je     1e5 <vn2_call_upper+0x55>
 199:	mov    rax,QWORD PTR [rdi]
 19c:	cmp    rcx,0x1
 1a0:	jne    1a8 <vn2_call_upper+0x18>
 1a2:	mov    esi,DWORD PTR [rsi]
 1a4:	xor    edi,edi
 1a6:	jmp    1d4 <vn2_call_upper+0x44>
 1a8:	mov    esi,DWORD PTR [rsi]
 1aa:	xor    edi,edi
 1ac:	nop    DWORD PTR [rax+0x0]
 1b0:	mov    r8,rdi
 1b3:	mov    r9,rcx
 1b6:	shr    r9,1
 1b9:	add    rdi,r9
 1bc:	mov    r10,rdi
 1bf:	shl    r10,0x5
 1c3:	cmp    DWORD PTR [rax+r10*1],esi
 1c7:	cmova  rdi,r8
 1cb:	sub    rcx,r9
 1ce:	cmp    rcx,0x1
 1d2:	jne    1b0 <vn2_call_upper+0x20>
 1d4:	mov    rcx,rdi
 1d7:	shl    rcx,0x5
 1db:	cmp    esi,DWORD PTR [rax+rcx*1]
 1de:	sbb    rdi,0xffffffffffffffff
 1e2:	mov    rcx,rdi
 1e5:	mov    QWORD PTR [rdx],rcx
 1e8:	xor    eax,eax
 1ea:	ret
 1eb:	nop    DWORD PTR [rax+rax*1+0x0]
00000000000001f0 <vn2_call_first>:
 1f0:	push   r15
 1f2:	push   r14
 1f4:	push   rbx
 1f5:	mov    rax,QWORD PTR [rdi]
 1f8:	mov    rdi,QWORD PTR [rdi+0x8]
 1fc:	mov    r9,rdi
 1ff:	test   rdi,rdi
 202:	je     253 <vn2_call_first+0x63>
 204:	cmp    rdi,0x1
 208:	jne    212 <vn2_call_first+0x22>
 20a:	mov    r10d,DWORD PTR [rsi]
 20d:	xor    r9d,r9d
 210:	jmp    244 <vn2_call_first+0x54>
 212:	mov    r10d,DWORD PTR [rsi]
 215:	xor    r9d,r9d
 218:	mov    r11,rdi
 21b:	nop    DWORD PTR [rax+rax*1+0x0]
 220:	mov    rbx,r9
 223:	mov    r14,r11
 226:	shr    r14,1
 229:	add    r9,r14
 22c:	mov    r15,r9
 22f:	shl    r15,0x5
 233:	cmp    DWORD PTR [rax+r15*1],r10d
 237:	cmovae r9,rbx
 23b:	sub    r11,r14
 23e:	cmp    r11,0x1
 242:	jne    220 <vn2_call_first+0x30>
 244:	mov    r11,r9
 247:	shl    r11,0x5
 24b:	cmp    DWORD PTR [rax+r11*1],r10d
 24f:	adc    r9,0x0
 253:	cmp    r9,rdi
 256:	je     27c <vn2_call_first+0x8c>
 258:	mov    rdi,r9
 25b:	shl    rdi,0x5
 25f:	mov    r10d,DWORD PTR [rax+rdi*1]
 263:	cmp    r10d,DWORD PTR [rsi]
 266:	jne    279 <vn2_call_first+0x89>
 268:	add    rax,rdi
 26b:	mov    QWORD PTR [rdx],r9
 26e:	mov    QWORD PTR [rcx],rax
 271:	xor    eax,eax
 273:	pop    rbx
 274:	pop    r14
 276:	pop    r15
 278:	ret
 279:	mov    rdi,r9
 27c:	mov    QWORD PTR [r8],rdi
 27f:	mov    eax,0x1
 284:	pop    rbx
 285:	pop    r14
 287:	pop    r15
 289:	ret
 28a:	nop    WORD PTR [rax+rax*1+0x0]
