<script lang="ts">
	import { untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	/** Un'entità giuridica, nuova o da modificare: dati fiscali, ricevute, pagamenti e registri. */
	let { data }: PageProps = $props();

	const months = Array.from({ length: 12 }, (_, i) =>
		new Date(2000, i, 1).toLocaleDateString(getLocale(), { month: 'long' })
	);
	const registries = [
		['sport_registry', m.registry_sport],
		['runts', m.registry_runts],
		['regional_music_schools', m.registry_music_schools],
		['pa_recognition', m.registry_pa]
	] as const;

	// lo stato del modulo nasce dall'entità caricata e poi vive per conto suo
	const e = untrack(() => data.entity);
	/** Il codice segue il nome finché non lo si cambia a mano. */
	let codeTouched = $state(!!e);
	let form = $state({
		code: e?.code ?? '',
		name: e?.name ?? '',
		legal_form: e?.legal_form ?? 'asd',
		ets_branch: e?.ets_branch ?? false,
		tax_code: e?.tax_code ?? '',
		vat_number: e?.vat_number ?? '',
		address: e?.address ?? '',
		fiscal_year_start_month: e?.fiscal_year_start_month ?? 1,
		stamp_duty: e?.stamp_duty ?? 'exempt',
		stamp_duty_text: e?.stamp_duty_text ?? '',
		credit_validity_months: e?.credit_validity_months ?? null,
		sepa_iban: e?.sepa_iban ?? '',
		admits_entity_members: e?.admits_entity_members ?? false,
		payment_instructions: e?.payment_instructions ?? '',
		registrations: (e?.registrations ?? []).map((r) => ({ ...r }))
	});

	const back = resolve('/(app)/impostazioni/organizzazione');
	const title = $derived(data.entity ? data.entity.name : m.org_entity_new());
	function save() {
		const body: Schemas['LegalEntityInput'] = {
			...form,
			vat_number: form.vat_number || null,
			address: form.address || null,
			stamp_duty_text: form.stamp_duty_text || null,
			credit_validity_months: form.credit_validity_months || null,
			sepa_iban: form.sepa_iban || null,
			payment_instructions: form.payment_instructions || null,
			ets_branch: form.legal_form === 'ecclesiastical' && form.ets_branch
		};
		return e
			? api(`/legal-entities/${e.id}`, { method: 'PUT', body })
			: api('/legal-entities', { method: 'POST', body });
	}
</script>

<svelte:head>
	<title>{title} · {m.app_name()}</title>
</svelte:head>

<PageHeader back={{ href: back, label: m.nav_organization() }} {title} />

<FormPage sections cancelHref={back} doneHref={back} onsubmit={save}>
	<PageSection title={m.booking_section_general()}>
		<div class="grid max-w-3xl gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="le-name">{m.org_name()}</Field.FieldLabel>
				<Input
					id="le-name"
					required
					bind:value={form.name}
					oninput={() => !codeTouched && (form.code = slug(form.name))}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-code">{m.org_code()}</Field.FieldLabel>
				<Input
					id="le-code"
					class="font-mono"
					required
					bind:value={form.code}
					oninput={() => (codeTouched = true)}
				/>
				<Field.FieldDescription>{m.org_code_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-form">{m.org_legal_form()}</Field.FieldLabel>
				<Choice
					id="le-form"
					items={data.legalForms.map((f) => ({ value: f.code, label: f.name }))}
					bind:value={form.legal_form}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-address">{m.org_address()}</Field.FieldLabel>
				<Input id="le-address" bind:value={form.address} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-tax">{m.people_tax_code()}</Field.FieldLabel>
				<Input
					id="le-tax"
					class="font-mono"
					inputmode="numeric"
					required
					bind:value={form.tax_code}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-vat">{m.org_vat_number()}</Field.FieldLabel>
				<Input id="le-vat" class="font-mono" inputmode="numeric" bind:value={form.vat_number} />
			</Field.Field>
		</div>
		{#if form.legal_form === 'ecclesiastical'}
			<Field.FieldGroup class="max-w-3xl">
				<Field.Field orientation="horizontal">
					<Switch id="le-ets" bind:checked={form.ets_branch} />
					<Field.FieldContent>
						<Field.FieldLabel for="le-ets">{m.org_ets_branch()}</Field.FieldLabel>
						<Field.FieldDescription>{m.org_ets_branch_hint()}</Field.FieldDescription>
					</Field.FieldContent>
				</Field.Field>
			</Field.FieldGroup>
		{/if}
		<Field.FieldGroup class="max-w-3xl">
			<Field.Field orientation="horizontal">
				<Switch id="le-entity-members" bind:checked={form.admits_entity_members} />
				<Field.FieldContent>
					<Field.FieldLabel for="le-entity-members">{m.entity_admits_members()}</Field.FieldLabel>
					<Field.FieldDescription>{m.entity_admits_members_hint()}</Field.FieldDescription>
				</Field.FieldContent>
			</Field.Field>
		</Field.FieldGroup>
	</PageSection>

	<PageSection title={m.org_section_fiscal()}>
		<div class="grid max-w-3xl gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="le-fy">{m.org_fiscal_year()}</Field.FieldLabel>
				<Choice
					id="le-fy"
					items={months.map((month, i) => ({ value: String(i + 1), label: month }))}
					value={String(form.fiscal_year_start_month)}
					onchange={(v) => (form.fiscal_year_start_month = Number(v))}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-credit">{m.org_credit_validity()}</Field.FieldLabel>
				<Input
					id="le-credit"
					type="number"
					min="1"
					placeholder={m.org_credit_forever()}
					bind:value={form.credit_validity_months}
				/>
				<Field.FieldDescription>{m.org_credit_validity_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-stamp">{m.org_stamp_duty()}</Field.FieldLabel>
				<Choice
					id="le-stamp"
					items={[
						{ value: 'exempt', label: m.org_stamp_exempt() },
						{ value: 'virtual', label: m.org_stamp_virtual() },
						{ value: 'physical', label: m.org_stamp_physical() }
					]}
					bind:value={form.stamp_duty}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="le-stamp-text">{m.org_stamp_text()}</Field.FieldLabel>
				<Input
					id="le-stamp-text"
					required={form.stamp_duty === 'virtual'}
					placeholder={form.stamp_duty === 'exempt'
						? m.org_stamp_exempt_example()
						: form.stamp_duty === 'virtual'
							? m.org_stamp_virtual_example()
							: ''}
					bind:value={form.stamp_duty_text}
				/>
				<Field.FieldDescription>{m.org_stamp_hint()}</Field.FieldDescription>
			</Field.Field>
		</div>
	</PageSection>

	<PageSection title={m.org_section_payments()}>
		<Field.Field class="max-w-3xl">
			<Field.FieldLabel for="le-sepa-iban">{m.org_sepa_iban()}</Field.FieldLabel>
			<Input id="le-sepa-iban" class="font-mono" bind:value={form.sepa_iban} />
			<Field.FieldDescription>{m.org_iban_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field class="max-w-3xl">
			<Field.FieldLabel for="le-how">{m.org_payment_instructions()}</Field.FieldLabel>
			<Textarea
				id="le-how"
				rows={4}
				maxlength={2000}
				placeholder={m.org_payment_instructions_example()}
				bind:value={form.payment_instructions}
			/>
			<Field.FieldDescription>{m.org_payment_instructions_hint()}</Field.FieldDescription>
		</Field.Field>
	</PageSection>

	<PageSection title={m.org_registrations()} class="border-b-0">
		{#snippet action()}
			<Button
				variant="outline"
				size="sm"
				onclick={() =>
					form.registrations.push({ registry: 'runts', number: '', since: null, until: null })}
			>
				<PlusIcon data-icon="inline-start" />
				{m.org_registry_add()}
			</Button>
		{/snippet}
		{#if form.registrations.length}
			<div class="flex max-w-3xl flex-col gap-2">
				{#each form.registrations as reg, i (i)}
					<div class="flex items-end gap-2">
						<Choice
							class="w-44"
							aria-label={m.org_registry()}
							items={registries.map(([code, label]) => ({ value: code, label: label() }))}
							bind:value={reg.registry}
						/>
						<Input
							class="flex-1"
							aria-label={m.org_registry_number()}
							placeholder={m.org_registry_number()}
							required
							bind:value={reg.number}
						/>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.org_registry_remove()}
							onclick={() => form.registrations.splice(i, 1)}
						>
							<XIcon />
						</Button>
					</div>
				{/each}
			</div>
		{/if}
	</PageSection>
</FormPage>
