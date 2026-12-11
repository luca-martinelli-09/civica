<script lang="ts">
	import { changesForm, clearFieldErrors, formError } from '#lib/field-errors.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import CalculatorIcon from '@lucide/svelte/icons/calculator';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import UnsavedGuard from '#lib/components/app/unsaved-guard.svelte';
	import { toast } from '#lib/toast.svelte.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import FormSection from '#lib/components/app/form-section.svelte';
	import FormActions from '#lib/components/app/form-actions.svelte';
	import CustomFieldSections, {
		changedValues
	} from '#lib/components/party/custom-field-sections.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import { countries, flag } from '#lib/countries.js';
	import { m } from '#lib/paraglide/messages.js';

	type PersonInput = Schemas['PersonInput'];

	/** Scheda anagrafica, uguale per creazione e modifica: i controlli veri li fa l'API. */
	let {
		initial,
		custom: saved = {},
		hidden,
		submitLabel,
		cancelHref,
		onsubmit
	}: {
		initial?: Partial<Schemas['Person']>;
		/** I valori dei campi personalizzati e quelli che l'account non legge (`GET /persons/{id}/custom`). */
		custom?: Record<string, unknown>;
		hidden?: string[];
		submitLabel: string;
		cancelHref: string;
		/** Salva la persona e poi, se ce ne sono, i campi personalizzati cambiati. */
		onsubmit: (input: PersonInput, custom: Record<string, unknown>) => Promise<void>;
	} = $props();

	const text = (v: string | null | undefined) => v ?? '';
	// svelte-ignore state_referenced_locally
	let form = $state({
		first_name: text(initial?.first_name),
		last_name: text(initial?.last_name),
		tax_code: text(initial?.tax_code),
		birth_date: text(initial?.birth_date),
		sex: text(initial?.sex),
		birth_place: text(initial?.birth_place),
		birth_country: text(initial?.birth_country),
		citizenship: text(initial?.citizenship),
		email: text(initial?.email),
		phone: text(initial?.phone),
		street: text(initial?.street),
		postal_code: text(initial?.postal_code),
		city: text(initial?.city),
		province: text(initial?.province),
		country: initial?.country ?? 'IT'
	});
	// svelte-ignore state_referenced_locally
	let custom = $state<Record<string, unknown>>({ ...saved });
	let pending = $state(false);
	let dirty = $state(false);
	let error = $state<string | null>(null);
	const countryList = countries().map((c) => ({
		value: c.code,
		label: `${flag(c.code)} ${c.name}`,
		keywords: c.code
	}));

	const orNull = (v: string) => (v.trim() === '' ? null : v);

	let places = $state<string[]>([]);
	let placeTimer: ReturnType<typeof setTimeout> | undefined;
	let taxError = $state<string | null>(null);

	/** Suggerimenti dei comuni mentre si scrive il luogo di nascita (`Nome (SIGLA)`). */
	function suggestPlaces() {
		clearTimeout(placeTimer);
		placeTimer = setTimeout(async () => {
			const q = form.birth_place.trim();
			places = q.length < 2 ? [] : await api<string[]>(`/places?${new URLSearchParams({ q })}`);
		}, 150);
	}

	async function computeTaxCode() {
		taxError = null;
		try {
			const res = await api<Schemas['ComputedTaxCode']>('/tax-code', {
				method: 'POST',
				body: {
					first_name: form.first_name,
					last_name: form.last_name,
					birth_date: orNull(form.birth_date),
					sex: (orNull(form.sex) as Schemas['Sex'] | null) ?? null,
					birth_place: orNull(form.birth_place),
					birth_country: orNull(form.birth_country)
				} satisfies Schemas['TaxCodeRequest']
			});
			form.tax_code = res.tax_code;
		} catch (e) {
			taxError = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const formEl = event.currentTarget as HTMLFormElement;
		clearFieldErrors(formEl);
		pending = true;
		error = null;
		try {
			dirty = false;
			await onsubmit(
				{
					first_name: form.first_name,
					last_name: form.last_name,
					tax_code: orNull(form.tax_code),
					birth_date: orNull(form.birth_date),
					sex: (orNull(form.sex) as Schemas['Sex'] | null) ?? null,
					birth_place: orNull(form.birth_place),
					birth_country: orNull(form.birth_country),
					citizenship: orNull(form.citizenship),
					email: orNull(form.email),
					phone: orNull(form.phone),
					street: orNull(form.street),
					postal_code: orNull(form.postal_code),
					city: orNull(form.city),
					province: orNull(form.province),
					country: form.country,
					preferred_locale: initial?.preferred_locale ?? null
				},
				changedValues(custom, saved)
			);
			toast(m.saved());
		} catch (e) {
			dirty = true;
			error = formError(e, formEl);
		} finally {
			pending = false;
		}
	}
</script>

<!-- i clic dei pulsanti interni, anche da tastiera, segnano le modifiche -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<form
	class="flex flex-col gap-6"
	onsubmit={submit}
	oninput={() => (dirty = true)}
	onchange={() => (dirty = true)}
	onclick={(e) => changesForm(e) && (dirty = true)}
>
	{#if error}<ErrorAlert message={error} />{/if}

	<FormSection title={m.person_section_identity()} columns={1}>
		<Field.FieldGroup class="grid gap-4 md:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="first_name">{m.person_first_name()}</Field.FieldLabel>
				<Input id="first_name" required autocomplete="off" bind:value={form.first_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="last_name">{m.person_last_name()}</Field.FieldLabel>
				<Input id="last_name" required autocomplete="off" bind:value={form.last_name} />
			</Field.Field>
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="tax_code">{m.people_tax_code()}</Field.FieldLabel>
				<div class="flex gap-2">
					<Input
						id="tax_code"
						class="font-mono uppercase"
						maxlength={16}
						autocomplete="off"
						bind:value={form.tax_code}
					/>
					<Button variant="outline" onclick={computeTaxCode}>
						<CalculatorIcon data-icon="inline-start" />
						{m.person_tax_code_compute()}
					</Button>
				</div>
				{#if taxError}
					<Field.FieldError>{taxError}</Field.FieldError>
				{:else}
					<Field.FieldDescription>{m.person_tax_code_hint()}</Field.FieldDescription>
				{/if}
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="birth_date">{m.person_birth_date()}</Field.FieldLabel>
				<DatePicker birth id="birth_date" bind:value={form.birth_date} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="sex">{m.person_sex()}</Field.FieldLabel>
				<Choice
					id="sex"
					items={[
						{ value: '', label: '—' },
						{ value: 'F', label: m.person_sex_f() },
						{ value: 'M', label: m.person_sex_m() }
					]}
					bind:value={form.sex}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="birth_place">{m.person_birth_place()}</Field.FieldLabel>
				<Input
					id="birth_place"
					list="birth-places"
					autocomplete="off"
					bind:value={form.birth_place}
					oninput={suggestPlaces}
				/>
				<datalist id="birth-places">
					{#each places as place (place)}<option value={place}></option>{/each}
				</datalist>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="birth_country">{m.person_birth_country()}</Field.FieldLabel>
				<SearchChoice id="birth_country" items={countryList} bind:value={form.birth_country} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="citizenship">{m.person_citizenship()}</Field.FieldLabel>
				<SearchChoice id="citizenship" items={countryList} bind:value={form.citizenship} />
			</Field.Field>
		</Field.FieldGroup>
	</FormSection>

	<FormSection title={m.person_section_contacts()} columns={1}>
		<Field.FieldGroup class="grid gap-4 md:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="email">{m.login_email()}</Field.FieldLabel>
				<Input id="email" type="email" autocomplete="off" bind:value={form.email} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="phone">{m.person_phone()}</Field.FieldLabel>
				<Input id="phone" type="tel" autocomplete="off" bind:value={form.phone} />
				<Field.FieldDescription>{m.person_phone_hint()}</Field.FieldDescription>
			</Field.Field>
		</Field.FieldGroup>
	</FormSection>

	<FormSection title={m.person_section_address()} columns={1}>
		<Field.FieldGroup class="grid gap-4 md:grid-cols-6">
			<Field.Field class="md:col-span-6">
				<Field.FieldLabel for="street">{m.person_street()}</Field.FieldLabel>
				<Input id="street" bind:value={form.street} />
			</Field.Field>
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="postal_code">{m.person_postal_code()}</Field.FieldLabel>
				<Input id="postal_code" bind:value={form.postal_code} />
			</Field.Field>
			<Field.Field class="md:col-span-3">
				<Field.FieldLabel for="city">{m.people_city()}</Field.FieldLabel>
				<Input id="city" bind:value={form.city} />
			</Field.Field>
			<Field.Field class="md:col-span-1">
				<Field.FieldLabel for="province">{m.person_province()}</Field.FieldLabel>
				<Input id="province" class="uppercase" maxlength={2} bind:value={form.province} />
			</Field.Field>
			<Field.Field class="md:col-span-6">
				<Field.FieldLabel for="country">{m.person_country()}</Field.FieldLabel>
				<SearchChoice
					id="country"
					items={countryList}
					clearable={false}
					bind:value={form.country}
				/>
			</Field.Field>
		</Field.FieldGroup>
	</FormSection>

	<CustomFieldSections entity="person" {hidden} bind:form={custom} />

	<FormActions {pending} {submitLabel} {cancelHref} />
</form>

<UnsavedGuard bind:dirty />
