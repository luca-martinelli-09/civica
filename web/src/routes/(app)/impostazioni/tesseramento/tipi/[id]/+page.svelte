<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	/** Un tipo di tessera: periodo, quota, categorie e modo di ammissione. */
	let { data }: PageProps = $props();

	const admissions: Record<string, () => string> = {
		board_resolution: m.admission_board_resolution,
		on_payment_with_ratification: m.admission_on_payment_with_ratification,
		delegated: m.admission_delegated
	};

	// lo stato del modulo nasce dal tipo caricato e poi vive per conto suo
	const t = untrack(() => data.type);
	let codeTouched = $state(!!t);
	let form = $state({
		code: t?.code ?? '',
		name: t?.name ?? '',
		period_kind: t?.period_kind ?? 'fixed',
		duration_months: t?.duration_months ?? 12,
		fixed_start: t?.fixed_start ?? '01-01',
		rollover_day: t?.rollover_day ?? '',
		// `saved`: il codice è già sui soci e non si cambia più
		categories: t?.categories.map((c) => ({ ...c, saved: true })) ?? [],
		minor_categories: t?.minor_categories ?? [],
		adult_category: t?.adult_category ?? '',
		admission_mode: t?.admission_mode ?? 'board_resolution',
		guardian_signature_rule: t?.guardian_signature_rule ?? 'one',
		active: t?.active ?? true,
		fee: (t?.fee_cents != null ? t.fee_cents / 100 : null) as number | null
	});

	const codes = $derived(form.categories.map((c) => c.code).filter(Boolean));
	const categoryItems = $derived(
		form.categories
			.filter((c) => c.code)
			.map((c) => ({ value: c.code, label: c.name.trim() || c.code }))
	);

	function removeCategory(i: number) {
		const code = form.categories[i].code;
		form.categories = form.categories.filter((_, n) => n !== i);
		form.minor_categories = form.minor_categories.filter((c) => c !== code);
		if (form.adult_category === code) form.adult_category = '';
	}

	const title = $derived(data.type?.name ?? m.ms_type_new());
	const back = $derived(`${resolve('/(app)/impostazioni/tesseramento')}?entita=${data.entity}`);
	const crumbs = $derived([
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.ms_title(), href: back }
	]);
	async function save() {
		const saved = await api<Schemas['Saved'] | undefined>(
			`/membership-types${t ? `/${t.id}` : ''}`,
			{
				method: t ? 'PUT' : 'POST',
				body: {
					...form,
					legal_entity_id: data.entity,
					fee_cents: form.fee != null && String(form.fee) !== '' ? toCents(form.fee) : null,
					fixed_start: form.period_kind === 'fixed' ? form.fixed_start : null,
					rollover_day: form.rollover_day || null,
					categories: form.categories
						.filter((c) => c.code)
						.map((c) => ({ code: c.code, name: c.name.trim() || c.code })),
					minor_categories: form.minor_categories.filter((c) => codes.includes(c)),
					adult_category: codes.includes(form.adult_category) ? form.adult_category : null
				} satisfies Schemas['MembershipTypeInput']
			}
		);
		// il tipo nuovo apre la sua pagina, al posto del modulo vuoto
		if (!t && saved)
			await goto(resolve('/(app)/impostazioni/tesseramento/tipi/[id]', { id: saved.id }), {
				replaceState: true,
				invalidateAll: true
			});
	}
</script>

<svelte:head><title>{title} · {data.site.name}</title></svelte:head>

<FormPage {title} {crumbs} cancelHref={t ? undefined : back} value={form} onsubmit={save}>
	<FormSection title={m.booking_section_general()}>
		<Field.Field>
			<Field.FieldLabel for="mt-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="mt-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="mt-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="mt-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="mt-fee">{m.ms_fee()}</Field.FieldLabel>
			<Input id="mt-fee" type="number" min="0" step="0.01" bind:value={form.fee} />
			<Field.FieldDescription>{m.ms_fee_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="mt-admission">{m.ms_admission()}</Field.FieldLabel>
			<Choice
				id="mt-admission"
				items={Object.entries(admissions).map(([code, label]) => ({
					value: code,
					label: label()
				}))}
				bind:value={form.admission_mode}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="mt-signatures">{m.signature_rule()}</Field.FieldLabel>
			<Choice
				id="mt-signatures"
				items={[
					{ value: 'one', label: m.signature_rule_one() },
					{ value: 'one_with_declaration', label: m.signature_rule_one_with_declaration() },
					{ value: 'both', label: m.signature_rule_both() }
				]}
				bind:value={form.guardian_signature_rule}
			/>
			<Field.FieldDescription>{m.ms_signature_rule_hint()}</Field.FieldDescription>
		</Field.Field>
		<SwitchField
			id="mt-active"
			class="md:col-span-2"
			label={m.checks_active()}
			bind:checked={form.active}
		/>
	</FormSection>

	<FormSection title={m.ms_period_kind()}>
		<Field.Field>
			<Field.FieldLabel for="mt-kind">{m.ms_period_kind()}</Field.FieldLabel>
			<Choice
				id="mt-kind"
				items={[
					{ value: 'fixed', label: m.ms_period_fixed() },
					{ value: 'rolling', label: m.ms_period_rolling() }
				]}
				bind:value={form.period_kind}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="mt-duration">{m.ms_duration()}</Field.FieldLabel>
			<Input id="mt-duration" type="number" min="1" max="120" bind:value={form.duration_months} />
		</Field.Field>
		{#if form.period_kind === 'fixed'}
			<Field.Field>
				<Field.FieldLabel for="mt-start">{m.ms_fixed_start()}</Field.FieldLabel>
				<Input
					id="mt-start"
					class="font-mono"
					pattern="\d\d-\d\d"
					required
					bind:value={form.fixed_start}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="mt-rollover">{m.ms_rollover()}</Field.FieldLabel>
				<Input
					id="mt-rollover"
					class="font-mono"
					pattern="\d\d-\d\d"
					bind:value={form.rollover_day}
				/>
				<Field.FieldDescription>{m.ms_rollover_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
	</FormSection>

	<FormSection title={m.ms_categories()} description={m.ms_categories_hint()} columns={1}>
		{#snippet action()}
			<Button
				variant="outline"
				size="sm"
				onclick={() =>
					(form.categories = [...form.categories, { code: '', name: '', saved: false }])}
			>
				<PlusIcon data-icon="inline-start" />
				{m.ms_category_add()}
			</Button>
		{/snippet}
		{#if form.categories.length}
			<div class="flex flex-col gap-2">
				{#each form.categories as c, i (i)}
					<div class="flex items-center gap-2">
						<Input
							aria-label={m.org_name()}
							placeholder={m.org_name()}
							required
							bind:value={c.name}
							oninput={() => !c.saved && (c.code = slug(c.name))}
						/>
						<Input
							aria-label={m.org_code()}
							class="w-40 font-mono"
							required
							disabled={c.saved}
							bind:value={c.code}
						/>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.ms_category_remove({ name: c.name || c.code })}
							onclick={() => removeCategory(i)}
						>
							<XIcon />
						</Button>
					</div>
				{/each}
			</div>
		{/if}
		{#if categoryItems.length > 0}
			<div class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="mt-minor">{m.ms_minor_categories()}</Field.FieldLabel>
					<Select.Root type="multiple" bind:value={form.minor_categories}>
						<Select.Trigger id="mt-minor" class="w-full">
							<span class="truncate">
								{categoryItems
									.filter((c) => form.minor_categories.includes(c.value))
									.map((c) => c.label)
									.join(', ') || m.ms_none()}
							</span>
						</Select.Trigger>
						<Select.Content>
							{#each categoryItems as c (c.value)}
								<Select.Item value={c.value} label={c.label}>{c.label}</Select.Item>
							{/each}
						</Select.Content>
					</Select.Root>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="mt-adult">{m.ms_adult_category()}</Field.FieldLabel>
					<Choice
						id="mt-adult"
						items={[{ value: '', label: m.ms_none() }, ...categoryItems]}
						bind:value={form.adult_category}
					/>
				</Field.Field>
			</div>
		{/if}
	</FormSection>
</FormPage>
