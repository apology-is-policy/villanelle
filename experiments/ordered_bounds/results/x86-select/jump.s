	.text
	.file	"jump.ll"
	.globl	vn2_call_lower_bound            # -- Begin function vn2_call_lower_bound
	.p2align	4, 0x90
	.type	vn2_call_lower_bound,@function
vn2_call_lower_bound:                   # @vn2_call_lower_bound
# %bb.0:                                # %entry
	movq	8(%rdi), %rax
	testq	%rax, %rax
	je	.LBB0_4
# %bb.1:                                # %entry
	movq	(%rdi), %rcx
	cmpq	$1, %rax
	jne	.LBB0_5
# %bb.2:
	xorl	%edi, %edi
.LBB0_3:                                # %and_rhs_0.i
	cmpl	%esi, (%rcx,%rdi,4)
	adcq	$0, %rdi
	movq	%rdi, %rax
.LBB0_4:                                # %vn2_ctrl_0.exit
	movq	%rax, (%rdx)
	xorl	%eax, %eax
	retq
.LBB0_5:                                # %b1_s4.i.preheader
	xorl	%r8d, %r8d
	jmp	.LBB0_6
	.p2align	4, 0x90
.LBB0_8:                                # %b1_s4.i
                                        #   in Loop: Header=BB0_6 Depth=1
	subq	%r9, %rax
	movq	%rdi, %r8
	cmpq	$1, %rax
	je	.LBB0_3
.LBB0_6:                                # %b1_s4.i
                                        # =>This Inner Loop Header: Depth=1
	movq	%rax, %r9
	shrq	%r9
	leaq	(%r9,%r8), %rdi
	cmpl	%esi, (%rcx,%rdi,4)
	jb	.LBB0_8
# %bb.7:                                # %b1_s4.i
                                        #   in Loop: Header=BB0_6 Depth=1
	movq	%r8, %rdi
	jmp	.LBB0_8
.Lfunc_end0:
	.size	vn2_call_lower_bound, .Lfunc_end0-vn2_call_lower_bound
                                        # -- End function
	.globl	vn2_call_upper_bound            # -- Begin function vn2_call_upper_bound
	.p2align	4, 0x90
	.type	vn2_call_upper_bound,@function
vn2_call_upper_bound:                   # @vn2_call_upper_bound
# %bb.0:                                # %entry
	movq	8(%rdi), %rax
	testq	%rax, %rax
	je	.LBB1_4
# %bb.1:                                # %entry
	movq	(%rdi), %rcx
	xorl	%edi, %edi
	jmp	.LBB1_2
	.p2align	4, 0x90
.LBB1_7:                                # %b1_s4.i
                                        #   in Loop: Header=BB1_2 Depth=1
	subq	%r8, %rax
.LBB1_2:                                # %entry
                                        # =>This Inner Loop Header: Depth=1
	cmpq	$1, %rax
	je	.LBB1_3
# %bb.5:                                # %b1_s4.i
                                        #   in Loop: Header=BB1_2 Depth=1
	movq	%rax, %r8
	shrq	%r8
	leaq	(%r8,%rdi), %r9
	cmpl	%esi, (%rcx,%r9,4)
	ja	.LBB1_7
# %bb.6:                                # %b1_s4.i
                                        #   in Loop: Header=BB1_2 Depth=1
	movq	%r9, %rdi
	jmp	.LBB1_7
.LBB1_3:                                # %and_rhs_0.i
	cmpl	(%rcx,%rdi,4), %esi
	sbbq	$-1, %rdi
	movq	%rdi, %rax
.LBB1_4:                                # %vn2_ctrl_1.exit
	movq	%rax, (%rdx)
	xorl	%eax, %eax
	retq
.Lfunc_end1:
	.size	vn2_call_upper_bound, .Lfunc_end1-vn2_call_upper_bound
                                        # -- End function
	.globl	vn2_call_first_equal            # -- Begin function vn2_call_first_equal
	.p2align	4, 0x90
	.type	vn2_call_first_equal,@function
vn2_call_first_equal:                   # @vn2_call_first_equal
# %bb.0:                                # %entry
	pushq	%rbx
	movq	(%rdi), %rax
	movq	8(%rdi), %rdi
	movq	%rdi, %r9
	testq	%rdi, %rdi
	je	.LBB2_4
# %bb.1:                                # %entry
	cmpq	$1, %rdi
	jne	.LBB2_6
# %bb.2:
	xorl	%r9d, %r9d
.LBB2_3:                                # %and_rhs_0.i.i
	cmpl	%esi, (%rax,%r9,4)
	adcq	$0, %r9
.LBB2_4:                                # %vn2_ctrl_0.exit.i
	cmpq	%rdi, %r9
	jne	.LBB2_10
# %bb.5:                                # %b0_run2.i
	movq	%rdi, (%r8)
	movl	$1, %eax
	popq	%rbx
	retq
.LBB2_10:                               # %b0_s3.i
	cmpl	%esi, (%rax,%r9,4)
	jne	.LBB2_12
# %bb.11:                               # %b0_run4.i
	leaq	(%rax,%r9,4), %rax
	movq	%r9, (%rdx)
	movq	%rax, (%rcx)
	xorl	%eax, %eax
	popq	%rbx
	retq
.LBB2_6:                                # %b1_s4.i.i.preheader
	xorl	%r11d, %r11d
	movq	%rdi, %r10
	jmp	.LBB2_7
	.p2align	4, 0x90
.LBB2_9:                                # %b1_s4.i.i
                                        #   in Loop: Header=BB2_7 Depth=1
	subq	%rbx, %r10
	movq	%r9, %r11
	cmpq	$1, %r10
	je	.LBB2_3
.LBB2_7:                                # %b1_s4.i.i
                                        # =>This Inner Loop Header: Depth=1
	movq	%r10, %rbx
	shrq	%rbx
	leaq	(%rbx,%r11), %r9
	cmpl	%esi, (%rax,%r9,4)
	jb	.LBB2_9
# %bb.8:                                # %b1_s4.i.i
                                        #   in Loop: Header=BB2_7 Depth=1
	movq	%r11, %r9
	jmp	.LBB2_9
.LBB2_12:                               # %b0_s5.i
	movq	%r9, (%r8)
	movl	$1, %eax
	popq	%rbx
	retq
.Lfunc_end2:
	.size	vn2_call_first_equal, .Lfunc_end2-vn2_call_first_equal
                                        # -- End function
	.globl	vn2_call_library_lower_bound    # -- Begin function vn2_call_library_lower_bound
	.p2align	4, 0x90
	.type	vn2_call_library_lower_bound,@function
vn2_call_library_lower_bound:           # @vn2_call_library_lower_bound
# %bb.0:                                # %entry
	movq	(%rdi), %rax
	movq	8(%rdi), %rcx
	xorl	%edi, %edi
	.p2align	4, 0x90
.LBB3_1:                                # %b1_entry.i
                                        # =>This Inner Loop Header: Depth=1
	testq	%rcx, %rcx
	je	.LBB3_4
# %bb.2:                                # %b1_s2.i
                                        #   in Loop: Header=BB3_1 Depth=1
	movq	%rcx, %r8
	shrq	%rcx
	leaq	(%rcx,%rdi), %r9
	cmpl	%esi, (%rax,%r9,4)
	jae	.LBB3_1
# %bb.3:                                # %b1_run5.i
                                        #   in Loop: Header=BB3_1 Depth=1
	incq	%r9
	notq	%rcx
	addq	%r8, %rcx
	movq	%r9, %rdi
	jmp	.LBB3_1
.LBB3_4:                                # %vn2_ctrl_3.exit
	movq	%rdi, (%rdx)
	xorl	%eax, %eax
	retq
.Lfunc_end3:
	.size	vn2_call_library_lower_bound, .Lfunc_end3-vn2_call_library_lower_bound
                                        # -- End function
	.section	".note.GNU-stack","",@progbits
	.addrsig
