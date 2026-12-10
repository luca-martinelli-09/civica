<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import type { Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import { dayName } from '#lib/weekdays.js';

	/**
	 * Un periodo di apertura o di chiusura dello spazio. L'apertura ha le sue fasce per giorno, con
	 * durata del turno, posti (negli spazi condivisi) e tariffario; vuoti = quelli dello spazio.
	 * Non salva da sé: restituisce il periodo al dialogo dello spazio.
	 */
	let {
		open = $bindable(false),
		period,
		kind,
		shared,
		lists,
		onsave
	}: {
		open?: boolean;
		period: Schemas['SpacePeriod'] | null;
		kind: 'open' | 'closed';
		shared: boolean;
		lists: Schemas['PriceList'][];
		onsave: (p: Schemas['SpacePeriod']) => void;
	} = $props();

	const KEYS = ['mo', 'tu', 'we', 'th', 'fr', 'sa', 'su'];
	type Band = {
		from: string;
		to: string;
		minutes: number | null;
		capacity: number | null;
		price_list: string;
	};
	type Day = { open: boolean; bands: Band[] };
	type Raw = {
		from?: string;
		to?: string;
		minutes?: number;
		capacity?: number;
		price_list?: string;
	};
	const blankBand = (): Band => ({
		from: '09:00',
		to: '12:00',
		minutes: null,
		capacity: null,
		price_list: ''
	});

	let form = $state({
		name: '',
		code: '',
		starts_on: '',
		ends_on: '',
		yearly: false,
		price_list: ''
	});
	let days = $state<Day[]>([]);
	let error = $state<string | null>(null);
	$effect(() => {
		if (!open) return;
		error = null;
		form = {
			name: period?.name ?? '',
			code: period?.code ?? '',
			starts_on: period?.starts_on ?? '',
			ends_on: period?.ends_on ?? '',
			yearly: period?.yearly ?? false,
			price_list: period?.price_list ?? ''
		};
		const hours = (period?.hours ?? {}) as Record<string, Raw[]>;
		days = KEYS.map((k) => ({
			open: period ? !!hours[k]?.length : true,
			bands: hours[k]?.length
				? hours[k].map((b) => ({
						from: b.from ?? '',
						to: b.to ?? '',
						minutes: b.minutes ?? null,
						capacity: b.capacity ?? null,
						price_list: b.price_list ?? ''
					}))
				: [blankBand()]
		}));
	});
	const kindOf = $derived(period?.kind ?? kind);
	const listItems = $derived([
		{ value: '', label: m.period_price_list_default() },
		...lists.map((l) => ({ value: l.code, label: l.name }))
	]);
	// le fasce del lunedì su tutti i giorni aperti
	function copyMonday() {
		days = days.map((d, i) =>
			i === 0 || !d.open ? d : { open: true, bands: days[0].bands.map((b) => ({ ...b })) }
		);
	}

	function save(e: SubmitEvent) {
		e.preventDefault();
		if (!form.yearly && form.ends_on < form.starts_on) {
			error = m.period_dates_order();
			return;
		}
		const hours =
			kindOf === 'open'
				? Object.fromEntries(
						KEYS.flatMap((k, i) =>
							days[i].open
								? [
										[
											k,
											days[i].bands.map((b) => ({
												from: b.from,
												to: b.to,
												...(b.minutes ? { minutes: Number(b.minutes) } : {}),
												...(shared && b.capacity ? { capacity: Number(b.capacity) } : {}),
												...(b.price_list ? { price_list: b.price_list } : {})
											}))
										]
									]
								: []
						)
					)
				: {};
		onsave({
			code: form.code || slug(form.name) || `periodo-${Date.now()}`,
			name: form.name,
			kind: kindOf,
			starts_on: form.starts_on,
			ends_on: form.ends_on,
			yearly: form.yearly,
			hours: hours as Schemas['SpacePeriod']['hours'],
			price_list: kindOf === 'open' && form.price_list ? form.price_list : null
		});
		open = false;
	}
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto sm:max-w-lg lg:max-w-4xl">
		<form class="flex flex-col gap-4" onsubmit={save}>
			<Dialog.Header>
				<Dialog.Title>
					{kindOf === 'open' ? m.period_open() : m.period_closed()}
				</Dialog.Title>
				<Dialog.Description>
					{kindOf === 'open' ? m.period_open_hint() : m.period_closed_hint()}
				</Dialog.Description>
			</Dialog.Header>
			<Field.FieldGroup>
				<Field.Field>
					<Field.FieldLabel for="pd-name">{m.org_name()}</Field.FieldLabel>
					<Input id="pd-name" required bind:value={form.name} />
				</Field.Field>
				<div class="grid gap-4 sm:grid-cols-3 sm:items-end">
					<Field.Field>
						<Field.FieldLabel for="pd-from">{m.period_from()}</Field.FieldLabel>
						<DatePicker id="pd-from" required bind:value={form.starts_on} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="pd-to">{m.period_to()}</Field.FieldLabel>
						<DatePicker id="pd-to" required bind:value={form.ends_on} />
					</Field.Field>
					<Field.Field orientation="horizontal" class="min-h-11">
						<Switch id="pd-yearly" bind:checked={form.yearly} />
						<Field.FieldLabel for="pd-yearly">{m.period_yearly()}</Field.FieldLabel>
					</Field.Field>
				</div>
				{#if form.yearly}
					<Field.FieldDescription>{m.period_yearly_hint()}</Field.FieldDescription>
				{/if}
				{#if kindOf === 'open'}
					<Field.Field>
						<Field.FieldLabel for="pd-list">{m.period_price_list()}</Field.FieldLabel>
						<Choice id="pd-list" items={listItems} bind:value={form.price_list} />
					</Field.Field>
					<Field.FieldSet>
						<Field.FieldLegend variant="label">{m.booking_settings_hours()}</Field.FieldLegend>
						<Field.FieldDescription>{m.period_bands_hint()}</Field.FieldDescription>
						<div
							class={[
								'hidden gap-2 pl-[6.5rem] text-xs text-muted-foreground sm:grid',
								shared
									? 'sm:grid-cols-[1fr_1fr_1fr_1fr_1.5fr_2.75rem]'
									: 'sm:grid-cols-[1fr_1fr_1fr_1.5fr_2.75rem]'
							]}
							aria-hidden="true"
						>
							<span>{m.spaces_close_from()}</span>
							<span>{m.spaces_close_to()}</span>
							<span>{m.period_minutes()}</span>
							{#if shared}<span>{m.period_capacity()}</span>{/if}
							<span>{m.period_band_list()}</span>
						</div>
						{#each days as d, i (i)}
							<div class="grid grid-cols-[6rem_1fr] items-start gap-2">
								<label class="flex min-h-11 items-center gap-2 text-sm">
									<Checkbox bind:checked={d.open} />
									{dayName(i)}
								</label>
								<div class="flex flex-col gap-2">
									{#each d.bands as b, j (j)}
										<div
											class={[
												'grid items-center gap-2',
												shared
													? 'sm:grid-cols-[1fr_1fr_1fr_1fr_1.5fr_2.75rem]'
													: 'sm:grid-cols-[1fr_1fr_1fr_1.5fr_2.75rem]'
											]}
										>
											<Input
												type="time"
												aria-label={`${dayName(i)} ${m.spaces_close_from()}`}
												disabled={!d.open}
												required={d.open}
												bind:value={b.from}
											/>
											<Input
												type="time"
												aria-label={`${dayName(i)} ${m.spaces_close_to()}`}
												disabled={!d.open}
												required={d.open}
												bind:value={b.to}
											/>
											<Input
												type="number"
												min="5"
												max="1440"
												aria-label={m.period_minutes()}
												placeholder={m.period_minutes_default()}
												disabled={!d.open}
												bind:value={b.minutes}
											/>
											{#if shared}
												<Input
													type="number"
													min="1"
													aria-label={m.period_capacity()}
													placeholder={m.period_capacity_default()}
													disabled={!d.open}
													bind:value={b.capacity}
												/>
											{/if}
											<Choice
												aria-label={m.period_band_list()}
												items={listItems}
												disabled={!d.open}
												bind:value={b.price_list}
											/>
											{#if j > 0}
												<Button
													variant="ghost"
													size="icon"
													aria-label={m.booking_settings_band_remove()}
													onclick={() => d.bands.splice(j, 1)}
												>
													<XIcon />
												</Button>
											{/if}
										</div>
									{/each}
									{#if d.open}
										<Button
											variant="ghost"
											size="sm"
											class="self-start"
											onclick={() => d.bands.push(blankBand())}
										>
											<PlusIcon data-icon="inline-start" />
											{m.booking_settings_band_add()}
										</Button>
									{/if}
								</div>
							</div>
						{/each}
						<Button variant="outline" size="sm" class="self-start" onclick={copyMonday}>
							{m.period_copy_monday()}
						</Button>
					</Field.FieldSet>
				{/if}
			</Field.FieldGroup>
			{#if error}<p class="text-sm text-destructive">{error}</p>{/if}
			<Dialog.Footer>
				<Button variant="ghost" onclick={() => (open = false)}>{m.cancel()}</Button>
				<Button type="submit">{m.period_confirm()}</Button>
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>
