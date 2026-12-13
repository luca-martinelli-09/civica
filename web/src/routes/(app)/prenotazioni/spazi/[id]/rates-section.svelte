<script lang="ts" module>
	/** Una tariffa dello spazio come la scrive il modulo (euro, orari «HH:MM»). */
	export type RateRow = {
		label: string;
		mode: string;
		euros: number;
		from: string;
		to: string;
		members: boolean;
		/** Condizione diversa da "solo soci", scritta nel file di configurazione: resta com'è. */
		other: unknown;
		formula: string;
		cap: number | null;
	};

	export const newRate = (): RateRow => ({
		label: '',
		mode: 'per_slot',
		euros: 0,
		from: '',
		to: '',
		members: false,
		other: null,
		formula: '',
		cap: null
	});
</script>

<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import Choice from '#lib/components/app/choice.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SortableList from '#lib/components/app/sortable-list.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le tariffe dello spazio, in ordine (si trascinano): prezzo, fascia oraria, soci, tetto. */
	let { rates = $bindable() }: { rates: RateRow[] } = $props();
</script>

<FormSection
	title={m.booking_settings_rates()}
	description={m.booking_settings_rates_hint()}
	columns={1}
>
	{#snippet action()}
		<Button variant="outline" size="sm" onclick={() => rates.push(newRate())}>
			<PlusIcon data-icon="inline-start" />
			{m.booking_settings_rate_add()}
		</Button>
	{/snippet}
	<SortableList bind:items={rates} name={(r) => r.label} class="gap-2">
		{#snippet row(r, i)}
			<div
				class="grid flex-1 grid-cols-2 items-center gap-2 rounded-md border p-3 sm:grid-cols-[1fr_9rem_7rem_7rem_7rem_auto]"
			>
				<Input aria-label={m.org_name()} placeholder={m.org_name()} required bind:value={r.label} />
				<Choice
					aria-label={m.booking_settings_mode()}
					items={[
						{ value: 'per_slot', label: m.booking_settings_per_slot() },
						{ value: 'per_person', label: m.booking_settings_per_person() },
						{ value: 'formula', label: m.booking_settings_formula() }
					]}
					bind:value={r.mode}
				/>
				<Input
					type="number"
					min="0"
					step="0.01"
					aria-label={m.invoice_price()}
					placeholder={m.invoice_price()}
					required
					bind:value={r.euros}
				/>
				<Input type="time" aria-label={m.booking_settings_rate_from()} bind:value={r.from} />
				<Input type="time" aria-label={m.booking_settings_rate_to()} bind:value={r.to} />
				<Button
					variant="ghost"
					size="icon"
					aria-label={m.booking_settings_rate_remove()}
					onclick={() => rates.splice(i, 1)}
				>
					<Trash2Icon />
				</Button>
				{#if r.mode === 'formula'}
					<Input
						class="col-span-2 font-mono sm:col-span-5"
						aria-label={m.booking_settings_formula()}
						placeholder="base + max(0, booking.people - 4) * 500"
						required
						bind:value={r.formula}
					/>
				{/if}
				<label class="col-span-1 flex min-h-9 items-center gap-2 text-sm sm:col-span-2">
					<Checkbox bind:checked={r.members} />
					{m.booking_settings_members()}
				</label>
				<Input
					type="number"
					min="0"
					step="0.01"
					aria-label={m.booking_settings_cap()}
					placeholder={m.booking_settings_cap()}
					bind:value={r.cap}
				/>
			</div>
		{/snippet}
	</SortableList>
</FormSection>
