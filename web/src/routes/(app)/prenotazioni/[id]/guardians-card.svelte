<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Firme dei tutori e consensi obbligatori dei minori della prenotazione: chi ha firmato, la
	 * firma che manca (si registra qui, allo sportello) e le informative non accettate.
	 */
	let { booking, minors }: { booking: string; minors: Schemas['MinorSigning'][] } = $props();

	let signing = $state<{ minor: Schemas['MinorSigning']; guardian: Schemas['GuardianRef'] } | null>(
		null
	);
	let open = $state(false);
	let declaration = $state(false);
	const needsDeclaration = $derived(
		signing?.minor.signatures.rule === 'one_with_declaration' &&
			signing.minor.signatures.missing.length + signing.minor.signatures.signed.length > 1
	);
	const sign = () =>
		api(`/bookings/${booking}/signatures`, {
			method: 'POST',
			body: {
				person_id: signing!.minor.person_id,
				guardian_id: signing!.guardian.id,
				declaration: needsDeclaration && declaration
			} satisfies Schemas['BookingSignatureInput']
		});
</script>

<PageSection title={m.booking_guardians_title()}>
	<ul class="flex flex-col divide-y text-sm">
		{#each minors as x (x.person_id)}
			<li class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
				<div class="flex flex-wrap items-center gap-2">
					<span class="font-medium">{x.name}</span>
					<Badge variant={x.signatures.complete ? 'secondary' : 'outline'}>
						{x.signatures.complete ? m.issued_signed() : m.issued_unsigned()}
					</Badge>
				</div>
				<div class="flex flex-wrap items-center gap-2 text-xs">
					{#each x.signatures.signed as s (s.guardian_id)}
						<span class="text-muted-foreground">✓ {s.name}</span>
					{/each}
					{#if !x.signatures.complete}
						{#each x.signatures.missing as g (g.id)}
							<Button
								size="sm"
								variant="outline"
								onclick={() => (
									(signing = { minor: x, guardian: g }),
									(declaration = false),
									(open = true)
								)}
							>
								{m.issued_sign({ name: g.name })}
							</Button>
						{:else}
							<span class="text-muted-foreground">{m.signatures_none()}</span>
						{/each}
					{/if}
				</div>
				{#if x.missing_consents.length}
					<p class="text-muted-foreground">
						{m.booking_guardians_missing_consents({ titles: x.missing_consents.join(', ') })}
					</p>
				{/if}
			</li>
		{/each}
	</ul>
</PageSection>

<FormDialog
	bind:open
	title={signing ? m.issued_sign_title({ name: signing.guardian.name }) : ''}
	submitLabel={m.issued_sign_submit()}
	onsubmit={sign}
>
	<p class="text-sm">{signing?.minor.name ?? ''}</p>
	{#if needsDeclaration}
		<Field.Field orientation="horizontal">
			<Checkbox id="booking-sign-declaration" bind:checked={declaration} />
			<Field.FieldLabel for="booking-sign-declaration" class="font-normal">
				{m.signatures_declaration()}
			</Field.FieldLabel>
		</Field.Field>
	{/if}
</FormDialog>
