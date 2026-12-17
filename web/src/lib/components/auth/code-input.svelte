<script lang="ts">
	import { REGEXP_ONLY_DIGITS } from 'bits-ui';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as InputOTP from '#lib/components/ui/input-otp/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Il codice di 6 cifre dell'app di autenticazione. Con `recovery` si può passare a un campo
	 * libero per un codice di recupero, che è più lungo e ha anche lettere.
	 */
	let {
		id,
		value = $bindable(''),
		recovery = false,
		invalid = false,
		hint
	}: {
		id: string;
		value?: string;
		recovery?: boolean;
		invalid?: boolean;
		hint?: string;
	} = $props();

	let byRecovery = $state(false);
	const ariaInvalid = $derived(invalid ? true : undefined);
</script>

<Field.Field data-invalid={ariaInvalid}>
	<Field.FieldLabel for={id}
		>{byRecovery ? m.twofa_recovery_label() : m.twofa_code_label()}</Field.FieldLabel
	>
	{#if byRecovery}
		<Input
			{id}
			name="code"
			autocomplete="off"
			autocapitalize="none"
			spellcheck={false}
			required
			bind:value
			aria-invalid={ariaInvalid}
		/>
	{:else}
		<InputOTP.Root
			inputId={id}
			name="code"
			maxlength={6}
			minlength={6}
			pattern={REGEXP_ONLY_DIGITS}
			pasteTransformer={(text) => text.replace(/\D/g, '')}
			required
			bind:value
			aria-invalid={ariaInvalid}
		>
			{#snippet children({ cells })}
				<InputOTP.Group>
					{#each cells as cell, i (i)}
						<InputOTP.Slot {cell} aria-invalid={ariaInvalid} />
					{/each}
				</InputOTP.Group>
			{/snippet}
		</InputOTP.Root>
	{/if}
	{#if hint}<Field.FieldDescription>{hint}</Field.FieldDescription>{/if}
	{#if recovery}
		<Button
			variant="link"
			size="sm"
			class="h-auto w-fit! self-start p-0"
			onclick={() => ((byRecovery = !byRecovery), (value = ''))}
		>
			{byRecovery ? m.twofa_use_app() : m.twofa_use_recovery()}
		</Button>
	{/if}
</Field.Field>
