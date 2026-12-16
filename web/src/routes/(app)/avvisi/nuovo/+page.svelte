<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import AnnouncementForm from '../announcement-form.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.an_new()} · {m.app_name()}</title></svelte:head>

<AnnouncementForm options={data.options} />
