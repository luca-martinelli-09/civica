<script lang="ts">
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import DatePicker from './date-picker.svelte';

	/** Data e ora affiancate al posto di `<input type="datetime-local">`: il valore resta
	 * 'aaaa-mm-ggThh:mm' (o '' senza data); l'ora mancante vale 00:00. */
	let {
		value = $bindable(''),
		id,
		required = false,
		disabled = false
	}: { value?: string; id?: string; required?: boolean; disabled?: boolean } = $props();

	const combine = (d: string, t: string) => (d ? `${d}T${t || '00:00'}` : '');
	let date = $state(value.slice(0, 10));
	let time = $state(value.slice(11, 16));
	// il valore cambiato da fuori (es. il modulo azzerato) riallinea le due parti
	$effect(() => {
		if (value !== combine(date, time)) [date, time] = [value.slice(0, 10), value.slice(11, 16)];
	});
</script>

<div class="flex gap-2">
	<DatePicker
		{id}
		{required}
		{disabled}
		bind:value={date}
		onValueChange={(d) => (value = combine(d, time))}
	/>
	<Input
		type="time"
		class="w-28 shrink-0"
		aria-label={m.date_time()}
		{required}
		{disabled}
		bind:value={time}
		oninput={() => (value = combine(date, time))}
	/>
</div>
