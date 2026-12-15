<script lang="ts">
	import MinusIcon from '@lucide/svelte/icons/minus';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { cn, type WithElementRef } from '#lib/utils.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { HTMLInputAttributes } from 'svelte/elements';

	/**
	 * Un numero intero in un campo solo: − a sinistra, il valore al centro, + a destra. Si scrive
	 * anche a mano (all'uscita torna fra `min` e `max`), freccia su/giù cambiano di `step`, i
	 * pulsanti si spengono ai limiti. Vuoto vale `null` (un campo facoltativo resta vuoto; con
	 * `required` torna al minimo). `id`, `aria-describedby` e gli altri attributi vanno al campo,
	 * così `Field.FieldLabel for=` e gli errori sotto il campo funzionano come con `Input`.
	 */
	type Props = WithElementRef<
		Omit<HTMLInputAttributes, 'type' | 'value' | 'min' | 'max' | 'step'>,
		HTMLInputElement
	> & {
		/** Il numero; vuoto è `null` (o il valore vuoto di partenza, es. `''`). */
		value?: number | string | null;
		min?: number | null;
		max?: number | null;
		step?: number;
		/** Le etichette dei pulsanti, se «Diminuisci»/«Aumenta» non dicono abbastanza. */
		decrementLabel?: string;
		incrementLabel?: string;
	};

	let {
		ref = $bindable(null),
		// senza valore di riserva: un campo facoltativo assente (`undefined`) si lega come vuoto
		value = $bindable(),
		min = null,
		max = null,
		step = 1,
		disabled = false,
		required = false,
		decrementLabel = m.number_field_decrement(),
		incrementLabel = m.number_field_increment(),
		class: className,
		onblur,
		...rest
	}: Props = $props();

	const clamp = (n: number) =>
		Math.min(max ?? Infinity, Math.max(min ?? -Infinity, Math.round(n / step) * step));
	const empty = $derived(value == null || value === '' || Number.isNaN(Number(value)));
	const canLess = $derived(!disabled && (empty || min == null || Number(value) > min));
	const canMore = $derived(!disabled && (empty || max == null || Number(value) < max));

	function nudge(dir: 1 | -1) {
		// da vuoto si parte dal minimo (o da zero)
		value = empty ? clamp(min ?? 0) : clamp(Number(value) + dir * step);
	}
</script>

<!-- max-w-44: nei Field i figli vanno a tutta larghezza, e − e + finirebbero lontani dal numero -->
<div
	data-slot="number-field"
	class={cn(
		'flex h-9 w-36 max-w-44 min-w-0 items-stretch overflow-hidden rounded-md border border-input bg-transparent shadow-xs transition-[color,box-shadow] dark:bg-input/30 pointer-coarse:h-11',
		'has-[input:focus-visible]:border-ring has-[input:focus-visible]:ring-3 has-[input:focus-visible]:ring-ring',
		'has-[input[aria-invalid=true]]:border-destructive has-[input[aria-invalid=true]]:ring-3 has-[input[aria-invalid=true]]:ring-destructive/20 dark:has-[input[aria-invalid=true]]:ring-destructive/40',
		disabled && 'opacity-50',
		className
	)}
>
	<button
		type="button"
		tabindex={-1}
		class="flex aspect-square h-full shrink-0 items-center justify-center text-muted-foreground transition-colors outline-none hover:bg-muted hover:text-foreground disabled:pointer-events-none disabled:opacity-40 [&_svg]:size-4"
		aria-label={decrementLabel}
		aria-controls={rest.id}
		disabled={!canLess}
		onclick={() => nudge(-1)}
	>
		<MinusIcon aria-hidden="true" />
	</button>
	<input
		bind:this={ref}
		data-slot="number-field-input"
		type="number"
		inputmode="numeric"
		min={min ?? undefined}
		max={max ?? undefined}
		{step}
		{disabled}
		{required}
		class="w-full min-w-0 flex-1 [appearance:textfield] bg-transparent px-1 text-center text-base tabular-nums outline-none disabled:cursor-not-allowed lg:text-sm [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
		bind:value
		onblur={(e) => {
			if (!empty) value = clamp(Number(value));
			else if (required) value = clamp(min ?? 0);
			onblur?.(e);
		}}
		{...rest}
	/>
	<button
		type="button"
		tabindex={-1}
		class="flex aspect-square h-full shrink-0 items-center justify-center text-muted-foreground transition-colors outline-none hover:bg-muted hover:text-foreground disabled:pointer-events-none disabled:opacity-40 [&_svg]:size-4"
		aria-label={incrementLabel}
		aria-controls={rest.id}
		disabled={!canMore}
		onclick={() => nudge(1)}
	>
		<PlusIcon aria-hidden="true" />
	</button>
</div>
