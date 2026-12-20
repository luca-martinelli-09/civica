<script lang="ts">
	import ClipboardCheckIcon from '@lucide/svelte/icons/clipboard-check';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { leaveDevice } from '#lib/register-queue.js';
	import NoticeDialog from '../dati/notice-dialog.svelte';
	import ProfileFields, { profileForm, saveProfileForm } from '../dati/profile-fields.svelte';
	import type { PageProps } from './$types';

	/**
	 * La revisione obbligatoria, una persona alla volta: i dati (se la segreteria ha chiesto di
	 * controllarli) con lo stesso modulo della modifica, e i consensi nuovi o aggiornati da
	 * scegliere. Un solo pulsante, Conferma, attivo anche senza modifiche; si può solo uscire.
	 */
	let { data }: PageProps = $props();
	const r = $derived(data.current);
	const self = $derived(r.person.relation === 'self');
	type C = Schemas['PersonConsent'];

	// svelte-ignore state_referenced_locally
	let form = $state(data.profile ? profileForm(data.profile) : null);
	// svelte-ignore state_referenced_locally
	let custom = $state<Record<string, unknown>>({ ...(data.custom?.values ?? {}) });
	// la scelta per ogni informativa: `yes`, `no` o ancora niente
	let choices = $state<Record<string, string>>({});
	let declarations = $state<Record<string, boolean>>({});

	/** C'era già una scelta, su una versione precedente dell'informativa. */
	const updated = (c: C) => c.history.length > 0 && c.history.at(-1)?.version !== c.version;
	const needsDeclaration = (c: C) =>
		!self &&
		choices[c.notice_id] === 'yes' &&
		c.guardian_signature_rule === 'one_with_declaration' &&
		r.person.other_guardian;

	let reading = $state<C | null>(null);
	let readOpen = $state(false);
	function read(c: C) {
		reading = c;
		readOpen = true;
	}

	async function confirm() {
		if (data.profile && data.custom && form)
			await saveProfileForm(data.profile, data.custom, form, custom);
		// le scelte fatte; un obbligatorio non spuntato è un no, che il server rifiuta sul suo campo
		const consents = r.consents
			.filter((c) => c.required || choices[c.notice_id])
			.map((c) => ({
				notice_id: c.notice_id,
				granted: choices[c.notice_id] === 'yes',
				declaration: needsDeclaration(c) && !!declarations[c.notice_id]
			}));
		await api(`/portal/people/${r.person.id}/review`, {
			method: 'POST',
			body: { consents } satisfies Schemas['PortalReviewInput']
		});
	}

	async function logout() {
		await leaveDevice(data.me);
		await api('/auth/logout', { method: 'POST' });
		await goto(resolve('/login'));
	}
</script>

<svelte:head><title>{m.portal_review_title()} · {data.site.name}</title></svelte:head>

<FormPage
	title={self ? m.portal_review_title() : m.portal_review_title_of({ name: r.person.first_name })}
	description={data.total > 1 ? m.portal_review_step({ current: 1, total: data.total }) : undefined}
	submitLabel={m.portal_review_confirm()}
	doneMessage={m.portal_review_done()}
	cancel={false}
	onsubmit={confirm}
>
	{#snippet extra()}
		<Button variant="ghost" onclick={logout}>{m.logout()}</Button>
	{/snippet}

	<Alert.Root role="status">
		<ClipboardCheckIcon aria-hidden="true" />
		<Alert.Title>
			{r.requests.length ? m.portal_review_requested() : m.portal_review_consents()}
		</Alert.Title>
		<Alert.Description>
			{#if r.requests.length}
				<ul class="flex flex-col gap-1">
					{#each r.requests as q (q.id)}
						<li class="break-words whitespace-pre-line text-foreground">{q.reason}</li>
					{/each}
				</ul>
				<p>{m.portal_review_requested_hint()}</p>
				{#if r.consents.length}<p>{m.portal_review_consents()}</p>{/if}
			{:else}
				<p>{m.portal_review_consents_hint()}</p>
			{/if}
		</Alert.Description>
	</Alert.Root>

	{#if data.profile && data.custom && form}
		<ProfileFields profile={data.profile} customData={data.custom} bind:form bind:custom />
	{/if}

	{#if r.consents.length}
		<FormSection
			title={m.portal_data_consents()}
			description={self
				? m.portal_data_consents_hint()
				: m.portal_data_consents_guardian({ name: r.person.first_name })}
			columns={1}
		>
			<ul class="-my-2 flex flex-col divide-y">
				{#each r.consents as c (c.notice_id)}
					{@const id = `consents.${c.notice_id}`}
					<li class="flex flex-col gap-3 py-4">
						<div class="flex flex-col gap-1">
							<span class="font-medium">{c.title}</span>
							{#if c.required || updated(c) || c.status === 'to_confirm'}
								<span class="flex flex-wrap items-center gap-2">
									{#if c.required}
										<Badge variant="outline">{m.portal_data_consent_required()}</Badge>
									{/if}
									{#if updated(c)}
										<Badge variant="secondary">{m.portal_review_updated()}</Badge>
									{:else if c.status === 'to_confirm'}
										<Badge variant="secondary">{m.consent_status_to_confirm()}</Badge>
									{/if}
								</span>
							{/if}
						</div>
						<Button
							variant="link"
							class="min-h-11 self-start px-0"
							onclick={() => read(c)}
							aria-label={m.portal_data_notice_read_of({ title: c.title })}
						>
							{m.portal_data_notice_read()}
						</Button>
						{#if c.required}
							<Field.Field orientation="horizontal">
								<Checkbox
									{id}
									bind:checked={
										() => choices[c.notice_id] === 'yes',
										(on) => (choices[c.notice_id] = on ? 'yes' : '')
									}
								/>
								<Field.FieldLabel for={id} class="font-normal">
									{m.portal_review_accept()}
								</Field.FieldLabel>
							</Field.Field>
						{:else}
							<Field.FieldSet>
								<Field.FieldLegend variant="label" class="sr-only">{c.title}</Field.FieldLegend>
								<RadioGroup.Root
									{id}
									bind:value={() => choices[c.notice_id] ?? '', (v) => (choices[c.notice_id] = v)}
									class="flex flex-col gap-0 sm:flex-row sm:gap-6"
								>
									<label class="flex min-h-11 items-center gap-3">
										<RadioGroup.Item value="yes" />
										{m.portal_review_grant()}
									</label>
									<label class="flex min-h-11 items-center gap-3">
										<RadioGroup.Item value="no" />
										{m.portal_review_deny()}
									</label>
								</RadioGroup.Root>
							</Field.FieldSet>
						{/if}
						{#if needsDeclaration(c)}
							<Field.Field orientation="horizontal">
								<Checkbox
									id="declaration-{c.notice_id}"
									bind:checked={
										() => !!declarations[c.notice_id], (on) => (declarations[c.notice_id] = on)
									}
								/>
								<Field.FieldLabel for="declaration-{c.notice_id}" class="font-normal">
									{m.portal_enroll_declaration()}
								</Field.FieldLabel>
							</Field.Field>
						{/if}
					</li>
				{/each}
			</ul>
		</FormSection>
	{/if}
</FormPage>

<NoticeDialog bind:open={readOpen} person={r.person.id} consent={reading} />
