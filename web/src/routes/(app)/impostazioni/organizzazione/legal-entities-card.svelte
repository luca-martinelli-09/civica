<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { structure }: { structure: Schemas['Structure'] } = $props();

	type Form = Omit<
		Schemas['LegalEntityInput'],
		| 'vat_number'
		| 'address'
		| 'registrations'
		| 'stamp_duty'
		| 'stamp_duty_text'
		| 'sepa_iban'
		| 'payment_instructions'
	> & {
		sepa_iban: string;
		payment_instructions: string;
		vat_number: string;
		address: string;
		stamp_duty: string;
		stamp_duty_text: string;
		registrations: Schemas['Registration'][];
	};
	const empty = (): Form => ({
		code: '',
		name: '',
		legal_form: 'asd',
		ets_branch: false,
		tax_code: '',
		vat_number: '',
		address: '',
		fiscal_year_start_month: 1,
		stamp_duty: 'exempt',
		stamp_duty_text: '',
		credit_validity_months: null,
		sepa_iban: '',
		payment_instructions: '',
		registrations: []
	});

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state<Form>(empty());
	/** Il codice segue il nome finché non lo si cambia a mano. */
	let codeTouched = $state(false);

	const formName = (code: string) =>
		structure.legal_forms.find((f) => f.code === code)?.name ?? code;
	const months = Array.from({ length: 12 }, (_, i) =>
		new Date(2000, i, 1).toLocaleDateString(getLocale(), { month: 'long' })
	);
	const registries = [
		['sport_registry', m.registry_sport],
		['runts', m.registry_runts],
		['regional_music_schools', m.registry_music_schools],
		['pa_recognition', m.registry_pa]
	] as const;
	const registryName = (code: string) => registries.find(([c]) => c === code)?.[1]() ?? code;

	function edit(entity?: Schemas['LegalEntity']) {
		editing = entity?.id ?? null;
		codeTouched = !!entity;
		form = entity
			? {
					...entity,
					vat_number: entity.vat_number ?? '',
					address: entity.address ?? '',
					stamp_duty_text: entity.stamp_duty_text ?? '',
					sepa_iban: entity.sepa_iban ?? '',
					payment_instructions: entity.payment_instructions ?? '',
					registrations: entity.registrations.map((r) => ({ ...r }))
				}
			: empty();
		open = true;
	}

	// Stripe: si apre l'onboarding di Stripe, che poi riporta qui
	let stripeError = $state<string | null>(null);
	async function connectStripe(entity: string) {
		stripeError = null;
		try {
			const link = await api<Schemas['StripeLink']>(`/legal-entities/${entity}/stripe-onboarding`, {
				method: 'POST'
			});
			window.location.assign(link.url);
		} catch (e) {
			stripeError =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}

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
		return editing
			? api(`/legal-entities/${editing}`, { method: 'PUT', body })
			: api('/legal-entities', { method: 'POST', body });
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.org_entities()}</h2></Card.Title>
		<Card.Description>{m.org_entities_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		{#if structure.legal_entities.length === 0}
			<p class="text-sm text-muted-foreground">{m.org_entities_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each structure.legal_entities as entity (entity.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="truncate font-medium">{entity.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<Badge variant="secondary">{formName(entity.legal_form)}</Badge>
								{#if entity.ets_branch}<Badge variant="outline">{m.org_ets_branch()}</Badge>{/if}
								{#each entity.registrations as r (r.registry + r.number)}
									<Badge variant="outline">{registryName(r.registry)} {r.number}</Badge>
								{/each}
								<span class="font-mono">{entity.tax_code}</span>
								{#if entity.stripe_charges_enabled}
									<Badge variant="outline">{m.org_stripe_ready()}</Badge>
								{/if}
							</div>
						</div>
						{#if !entity.stripe_charges_enabled}
							<Button variant="outline" size="sm" onclick={() => connectStripe(entity.id)}>
								{entity.stripe_charges_enabled === false
									? m.org_stripe_resume()
									: m.org_stripe_connect()}
							</Button>
						{/if}
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.org_edit({ name: entity.name })}
							onclick={() => edit(entity)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
		{#if stripeError}<ErrorAlert message={stripeError} />{/if}
	</Card.Content>
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.org_entity_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.org_entity_new()} onsubmit={save}>
	<Field.FieldGroup>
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
				items={structure.legal_forms.map((f) => ({ value: f.code, label: f.name }))}
				bind:value={form.legal_form}
			/>
		</Field.Field>
		{#if form.legal_form === 'ecclesiastical'}
			<Field.Field orientation="horizontal">
				<Field.FieldContent>
					<Field.FieldLabel for="le-ets">{m.org_ets_branch()}</Field.FieldLabel>
					<Field.FieldDescription>{m.org_ets_branch_hint()}</Field.FieldDescription>
				</Field.FieldContent>
				<Switch id="le-ets" bind:checked={form.ets_branch} />
			</Field.Field>
		{/if}
		<div class="grid gap-4 sm:grid-cols-2">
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
		<Field.Field>
			<Field.FieldLabel for="le-address">{m.org_address()}</Field.FieldLabel>
			<Input id="le-address" bind:value={form.address} />
		</Field.Field>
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
			<Field.FieldLabel for="le-sepa-iban">{m.org_sepa_iban()}</Field.FieldLabel>
			<Input id="le-sepa-iban" class="font-mono" bind:value={form.sepa_iban} />
			<Field.FieldDescription>{m.org_iban_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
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
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.org_registrations()}</Field.FieldLegend>
			<div class="flex flex-col gap-2">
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
				<Button
					variant="link"
					class="self-start px-0"
					onclick={() =>
						form.registrations.push({
							registry: 'runts',
							number: '',
							since: null,
							until: null
						})}
				>
					<PlusIcon data-icon="inline-start" />
					{m.org_registry_add()}
				</Button>
			</div>
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>
