<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, type Schemas } from '#lib/api.js';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RichText from '#lib/components/app/rich-text.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { countryName } from '#lib/countries.js';
	import { customValue } from '#lib/custom-fields.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { signupFields } from '#lib/signup-labels.js';

	/**
	 * I dati di una registrazione fatta quando l'account c'era già: cosa si aggiungerebbe alla scheda
	 * di chi accede, che decide. Chi conosce nome ed email può averli inviati al posto suo.
	 */
	let { signup }: { signup: Schemas['PendingSignup'] } = $props();

	const address = $derived.by(() => {
		const p = signup.person;
		const town = [p.postal_code, p.city, p.province && `(${p.province})`].filter(Boolean).join(' ');
		const abroad = p.country && p.country !== 'IT' ? countryName(p.country) : null;
		return [p.street, town, abroad].filter(Boolean).join(', ');
	});
	const items = $derived.by(() => {
		const p = signup.person;
		const name = (code?: string | null) => code && countryName(code);
		const sex = { F: m.person_sex_f, M: m.person_sex_m };
		const person: [Schemas['SignupField'], string | null | undefined][] = [
			['tax_code', p.tax_code],
			['sex', p.sex && sex[p.sex]()],
			['birth_date', p.birth_date && date(p.birth_date)],
			['birth_place', p.birth_place],
			['birth_country', name(p.birth_country)],
			['citizenship', name(p.citizenship)],
			['phone', p.phone],
			['address', address]
		];
		const values = signup.values as Record<string, unknown>;
		return [
			...person.filter(([, v]) => v).map(([f, value]) => ({ label: signupFields[f](), value })),
			...signup.fields.map((f) => ({
				label: f.label,
				value: customValue(
					f,
					values[f.key],
					f.option_list_id ? [{ id: f.option_list_id, items: f.options }] : []
				)
			}))
		];
	});

	const add = () =>
		(confirmation = {
			title: m.portal_signup_add(),
			detail: m.portal_signup_title({ date: date(signup.sent_at) }),
			action: m.portal_signup_add(),
			done: m.portal_signup_added(),
			run: async () => {
				try {
					await api('/portal/family-signup', {
						method: 'POST',
						body: { sent_at: signup.sent_at } satisfies Schemas['PendingSignupAcceptance']
					});
				} finally {
					// anche dopo un errore: se è arrivata un'altra registrazione si rivede quella
					await invalidateAll();
				}
			}
		});

	let confirmation = $state<Confirmation | null>(null);
	const discard = () =>
		(confirmation = {
			title: m.portal_signup_discard_title(),
			run: () => api('/portal/family-signup', { method: 'DELETE' })
		});

	let reading = $state<Schemas['SignupNotice'] | null>(null);
	let readOpen = $state(false);
</script>

<PageSection title={m.portal_signup_title({ date: date(signup.sent_at) })}>
	{#snippet description()}{m.portal_signup_hint()}{/snippet}
	{#if items.length}<DescList {items} />{/if}
	{#if signup.consents.length}
		<div class="flex flex-col gap-1 text-sm">
			<h3 class="font-medium">{m.portal_signup_consents()}</h3>
			<ul class="flex flex-col">
				{#each signup.consents as n (n.id)}
					<li class="flex flex-wrap items-center gap-x-2">
						<span>{n.title} · {n.entity_name}</span>
						<Button
							variant="link"
							size="sm"
							class="px-1"
							aria-label={m.portal_data_notice_read_of({ title: n.title })}
							onclick={() => ((reading = n), (readOpen = true))}>{m.safeguarding_read()}</Button
						>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
	<div class="flex flex-wrap gap-2">
		<Button onclick={add}>
			{m.portal_signup_add()}
		</Button>
		<Button variant="destructive" onclick={discard}>
			{m.portal_signup_discard()}
		</Button>
	</div>
</PageSection>

<ConfirmDialog bind:confirmation />

<Dialog.Root bind:open={readOpen}>
	<Dialog.Content class="flex max-h-[90svh] flex-col sm:max-w-4xl">
		<Dialog.Header>
			<Dialog.Title>{reading?.title}</Dialog.Title>
			<Dialog.Description>
				{reading ? m.notices_version({ version: reading.version }) : ''}
			</Dialog.Description>
		</Dialog.Header>
		<div class="min-h-0 flex-1 overflow-y-auto">
			<RichText html={reading?.body ?? ''} />
		</div>
		<Dialog.Footer>
			<Button variant="outline" onclick={() => (readOpen = false)}>{m.close()}</Button>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
