<script lang="ts">
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import { DateFormatter, parseDate, today, type DateValue } from '@internationalized/date';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Calendar } from '#lib/components/ui/calendar/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { cn } from '#lib/utils.js';

	/** Scelta di una data con il calendario di shadcn. Il valore resta la stringa di
	 * `<input type="date">` ('aaaa-mm-gg' o ''), così `bind:value` non cambia; l'`id` va sul
	 * pulsante, che riceve etichetta, focus ed errori di campo. Un input data nascosto porta
	 * `name`, `required`, `min` e `max` nella validazione nativa del modulo. `birth` apre il
	 * calendario con mese e anno a tendina, fino a oggi. */
	let {
		value = $bindable(''),
		id,
		name,
		min,
		max,
		required = false,
		disabled = false,
		birth = false,
		placeholder = m.date_pick(),
		class: className,
		onValueChange,
		...rest
	}: {
		value?: string | null;
		id?: string;
		name?: string;
		min?: string;
		max?: string;
		required?: boolean;
		disabled?: boolean;
		birth?: boolean;
		placeholder?: string;
		class?: string;
		onValueChange?: (value: string) => void;
		'aria-label'?: string;
		'aria-invalid'?: boolean | 'true' | 'false';
		'aria-describedby'?: string;
	} = $props();

	let open = $state(false);
	let trigger = $state<HTMLButtonElement | null>(null);
	let content = $state<HTMLElement | null>(null);

	const parse = (iso: string | null | undefined): DateValue | undefined => {
		try {
			return iso ? parseDate(iso) : undefined;
		} catch {
			return undefined;
		}
	};
	const selected = $derived(parse(value));
	const minValue = $derived(parse(min) ?? (birth ? parseDate('1900-01-01') : undefined));
	const maxValue = $derived(parse(max) ?? (birth ? today('Europe/Rome') : undefined));
	const label = $derived(
		selected
			? new DateFormatter(getLocale(), { dateStyle: 'medium' }).format(selected.toDate('UTC'))
			: ''
	);

	// all'apertura il focus va sul giorno scelto (o su oggi), non sul primo pulsante: le frecce muovono subito
	function focusDay(e: Event) {
		const day = [
			'[data-selected]',
			'[data-today]',
			':not([data-disabled]):not([data-outside-month])'
		]
			.map((q) => content?.querySelector<HTMLElement>(`[data-bits-day]${q}`))
			.find(Boolean);
		if (!day) return;
		e.preventDefault();
		day.focus();
	}

	function set(next: string) {
		value = next;
		onValueChange?.(next);
		open = false;
	}
</script>

<div class={cn('relative w-full min-w-0', className)}>
	<Popover.Root bind:open>
		<Popover.Trigger {disabled}>
			{#snippet child({ props })}
				<Button
					{...props}
					{...rest}
					bind:ref={trigger}
					{id}
					variant="outline"
					class="w-full min-w-0 justify-start border-input bg-transparent font-normal hover:bg-transparent aria-expanded:bg-transparent dark:bg-input/30 dark:hover:bg-input/50 dark:aria-expanded:bg-input/30"
				>
					<CalendarIcon data-icon="inline-start" class="opacity-60" />
					<span class={cn('truncate', !label && 'text-muted-foreground')}
						>{label || placeholder}</span
					>
				</Button>
			{/snippet}
		</Popover.Trigger>
		<Popover.Content
			class="w-auto gap-2 p-0"
			align="start"
			bind:ref={content}
			onOpenAutoFocus={focusDay}
		>
			<Calendar
				type="single"
				value={selected}
				onValueChange={(d) => d && set(d.toString())}
				locale={getLocale()}
				weekStartsOn={1}
				preventDeselect
				{minValue}
				{maxValue}
				captionLayout={birth ? 'dropdown' : 'label'}
				class="pointer-coarse:[--cell-size:--spacing(11)]"
			/>
			{#if !required && value}
				<div class="px-3 pb-3">
					<Button variant="ghost" size="sm" class="w-full" onclick={() => set('')}>
						{m.date_clear()}
					</Button>
				</div>
			{/if}
		</Popover.Content>
	</Popover.Root>
	<!-- validazione nativa (required, min, max): il browser mette il focus qui, lo si passa al pulsante -->
	<input
		type="date"
		class="sr-only"
		tabindex="-1"
		aria-hidden="true"
		{name}
		{required}
		{min}
		{max}
		{disabled}
		value={value ?? ''}
		onfocus={() => trigger?.focus()}
	/>
</div>
