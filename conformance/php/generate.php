<?php

// Runs every case in ../cases through setbased/rijksregisternummer and writes ../fixtures/<group>.json with a
// provenance header. Each fixture entry is self-contained: { id, input, out }.
//
// Every register number comes from the made-up inputs in spec(): nothing is copied from the upstream tests or
// documentation. Cases refer to those numbers by key ({ "$number": "rrn-male-1983" }) or to a derivation by name
// ({ "$gen": "a_human" }), and fixtures/synthetic.json maps every number and derived literal to its inputs.

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use SetBased\Rijksregisternummer\Rijksregisternummer as R;
use SetBased\Rijksregisternummer\RijksregisternummerHelper as H;

const GENERATOR = 'conformance/php/generate.php';
const DEFAULT_PATTERN = '/[\.\-\ ]/';

$casesDir = dirname(__DIR__) . '/cases';
$outDir = dirname(__DIR__) . '/fixtures';
@mkdir($outDir, 0o755, true);

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);

$registry = registry();
$created = [];
foreach (glob($casesDir . '/*.json') ?: [] as $file) {
    $group = basename($file, '.json');
    $cases = json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR);
    $out = [];
    foreach ($cases['cases'] as $case) {
        $entries = [];
        // A case with "each" runs once per spec number whose isValid() result is that category.
        if (isset($case['each'])) {
            foreach ($registry['numbers'] as $key => $entry) {
                if ($case['each'] === 'all' || $entry['isValid'] === $case['each']) {
                    $reference = $case['fn'] === 'create' ? ['$spec' => $key] : ['$number' => $key];
                    $entries[] = emit($case, str_replace('*', $key, $case['id']), $reference, $registry);
                }
            }
        } else {
            $entries[] = emit($case, $case['id'], $case['input'] ?? null, $registry);
        }
        foreach ($entries as $entry) {
            $out[] = $entry;
            if ($group === 'create') {
                $created[$entry['id']] = $entry;
            }
        }
    }
    write("$outDir/$group.json", provenance($versions) + ['group' => $group, 'cases' => $out]);
}

// A number PHP's create() returns for a case outside spec() derives from that case's made-up input too.
$known = array_column($registry['numbers'], 'value');
foreach ($created as $id => $entry) {
    preg_match_all('/\d{11,}/', (string)json_encode($entry['out']), $matches);
    foreach (array_unique($matches[0]) as $literal) {
        if (!in_array($literal, $known, true)) {
            $known[] = $literal;
            $registry['derived']["case-$id"] = [
                'of' => "the input of case $id",
                'how' => 'PHP create() output for a made-up case input',
                'value' => $literal,
            ];
        }
    }
}

write("$outDir/synthetic.json", provenance($versions) + $registry);

//----------------------------------------------------------------------------------------------------------------------
// Made-up inputs

/**
 * key => [birthday, sequence, type, what PHP's isValid() says about create()'s result].
 *
 * 'valid', 'invalid' or 'throws'. The last three groups hold inputs that PHP's create() turns into a number
 * its own isValid() rejects, can't inspect, or accepts for input it should have refused.
 *
 * No made-up number is anyone's real number. The rules are the register's (IT000, "Wijze van toekenning",
 * "Onvolledige geboortedatum" and "Onbekende geboortedatum", and the FAQ of the Flemish government's MAGDA
 * platform):
 *
 * - For a complete birth date the sequence runs from 001 to 997 for men and from 002 to 998 for women, in
 *   the order of registration. The 500th child of one gender born on one day is moved to the scheme for
 *   incomplete dates. So 997 and 998 are the 499th child of that gender born that day. That happened on the
 *   dates used to stand for an unknown birth date (1 January, 1 July and 31 December), which are not used
 *   here; on any other day it is far above the number of births (about 300 a day in Belgium).
 * - For an incomplete birth date (the month or the whole date unknown) the sequence is the rank within the
 *   birth year and rolls over to the next day digits. Those series are in use: the 00.00.00 to 00.00.31
 *   series were exhausted by 2024. So no number with an unknown birth year is made here, and a number with
 *   an unknown month only for a year in the 2090s, which nobody has been born in yet.
 * - The register never assigns 000 or 999, a date that does not exist, or a month outside the four bands.
 *   Those numbers are used where an invalid one is needed.
 *
 * @return array<string, array{0: string, 1: int, 2: int, 3: string}>
 */
function spec(): array
{
    $rrn = H::TYPE_RIJKSREGISTERNUMMER;
    $bisUnknown = H::TYPE_BISNUMMER_UNKNOWN_GENDER;
    $bisKnown = H::TYPE_BISNUMMER_KNOWN_GENDER;
    $selfAssigned = H::TYPE_SELF_ASSIGNED;

    return [
        // Complete birth dates.
        'rrn-male-1983' => ['1983-09-17', 997, $rrn, 'valid'],
        'rrn-female-1990' => ['1990-11-02', 998, $rrn, 'valid'],
        'rrn-female-1999' => ['1999-10-19', 998, $rrn, 'valid'],
        'rrn-born-2004' => ['2004-06-30', 998, $rrn, 'valid'],
        'rrn-leap-day-1996' => ['1996-02-29', 998, $rrn, 'valid'],
        'rrn-leap-day-2000' => ['2000-02-29', 997, $rrn, 'valid'],
        'rrn-check-digits-01' => ['1983-09-14', 997, $rrn, 'valid'],
        'bis-unknown-gender' => ['1983-09-17', 998, $bisUnknown, 'valid'],
        'bis-known-gender' => ['1990-11-02', 997, $bisKnown, 'valid'],
        'self-assigned' => ['2004-06-30', 998, $selfAssigned, 'valid'],
        // The last encoded month of each band.
        'month-12' => ['1983-12-17', 997, $rrn, 'valid'],
        'month-32' => ['1983-12-17', 998, $bisUnknown, 'valid'],
        'month-52' => ['1983-12-17', 997, $bisKnown, 'valid'],
        'month-72' => ['1983-12-17', 998, $selfAssigned, 'valid'],
        // The month is unknown: only for a year that nobody has been born in yet.
        'year-known-only' => ['2091-00-00', 998, $rrn, 'valid'],
        'year-known-day-99' => ['2096-00-99', 998, $rrn, 'valid'],
        'month-20' => ['2092-00-00', 998, $bisUnknown, 'valid'],
        'month-40' => ['2093-00-00', 997, $bisKnown, 'valid'],
        'month-60' => ['2094-00-00', 998, $selfAssigned, 'valid'],
        // Invalid numbers, which the register never assigns: a date that does not exist, or a sequence of 0 or 999.
        'invalid-date-feb-30' => ['2004-02-30', 1, $rrn, 'invalid'],
        'invalid-date-feb-29' => ['2001-02-29', 1, $rrn, 'invalid'],
        'invalid-date-april-31' => ['2004-04-31', 1, $rrn, 'invalid'],
        'sequence-zero' => ['1983-09-17', 0, $rrn, 'invalid'],
        'sequence-999' => ['1983-09-17', 999, $rrn, 'invalid'],
        // An unknown birth year, which only exists in series the register is assigning: shown with a sequence it never assigns.
        'unknown-year-sequence-999' => ['2000-00-99', 999, $rrn, 'invalid'],
        // A number isValid() can't inspect: the month is outside the four bands.
        'invalid-month-13' => ['1983-13-17', 1, $rrn, 'throws'],
        // Inputs PHP's create() should refuse: a birthday that is not a date, and a year it reads as 1999 or 2000.
        'birthday-garbage' => ['not-a-date', 999, $rrn, 'invalid'],
        'year-1899' => ['1899-03-19', 998, $rrn, 'valid'],
        'year-2100' => ['2100-03-19', 998, $rrn, 'valid'],
    ];
}

/** @return array{numbers: array<string, array>, derived: array<string, array>} */
function registry(): array
{
    $numbers = [];
    foreach (spec() as $key => [$birthday, $sequence, $type, $expected]) {
        $value = H::create($birthday, $sequence, $type);
        $isValid = attempt(fn() => H::isValid($value));
        $actual = !$isValid['ok'] ? 'throws' : ($isValid['value'] ? 'valid' : 'invalid');
        if ($actual !== $expected) {
            throw new RuntimeException("$key: expected isValid() to be $expected, got $actual for $value");
        }
        $numbers[$key] = [
            'value' => $value,
            'birthday' => $birthday,
            'sequence' => $sequence,
            'type' => $type,
            'isValid' => $actual,
        ];
    }

    return ['numbers' => $numbers, 'derived' => derivations($numbers)];
}

/** @return array<string, array{of: string, how: string, value: string}> */
function derivations(array $numbers): array
{
    $a = $numbers['rrn-male-1983']['value'];
    [$yy, $mm, $dd, $nnn, $cc] = explode('.', str_replace('-', '.', H::format($a)));
    $lastDigit = (int)substr($a, 10, 1);

    return [
        // Human format, and the separators clean() removes by default.
        'a_human' => ['of' => 'rrn-male-1983', 'how' => 'human format yy.mm.dd-nnn.cc', 'value' => "$yy.$mm.$dd-$nnn.$cc"],
        'a_spaces' => ['of' => 'rrn-male-1983', 'how' => 'groups joined by spaces', 'value' => "$yy $mm $dd $nnn $cc"],
        'a_dots_space_dash' => [
            'of' => 'rrn-male-1983',
            'how' => 'groups joined by dots, a space and a dash',
            'value' => "$yy.$mm.$dd - $nnn.$cc",
        ],
        'a_leading_space' => ['of' => 'rrn-male-1983', 'how' => 'leading space', 'value' => " $a"],
        'a_trailing_space' => ['of' => 'rrn-male-1983', 'how' => 'trailing space', 'value' => "$a "],
        // Characters the default pattern keeps.
        'a_slash' => ['of' => 'rrn-male-1983', 'how' => 'slash after the fourth digit', 'value' => substr($a, 0, 4) . '/' . substr($a, 4)],
        'a_tab' => ['of' => 'rrn-male-1983', 'how' => 'trailing tab', 'value' => "$a\t"],
        'a_letters' => ['of' => 'rrn-male-1983', 'how' => 'prefix abc', 'value' => "abc$a"],
        'a_arabic_indic' => [
            'of' => 'rrn-male-1983',
            'how' => 'each digit replaced by an Arabic-Indic digit',
            'value' => strtr($a, array_combine(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'], ['٠', '١', '٢', '٣', '٤', '٥', '٦', '٧', '٨', '٩'])),
        ],
        // Removed only by the /\D/ pattern.
        'a_mixed_nondigits' => [
            'of' => 'rrn-male-1983',
            'how' => 'a newline, a backspace and a non-ASCII letter inserted',
            'value' => substr($a, 0, 3) . "\n" . substr($a, 3, 4) . "\x08" . substr($a, 7, 2) . 'é' . substr($a, 9),
        ],
        // Wrong lengths.
        'a_ten_digits' => ['of' => 'rrn-male-1983', 'how' => 'last digit dropped', 'value' => substr($a, 0, 10)],
        'a_twelve_digits' => ['of' => 'rrn-male-1983', 'how' => 'a 7 appended', 'value' => "{$a}7"],
        // Newlines around a valid number.
        'a_trailing_newline' => ['of' => 'rrn-male-1983', 'how' => 'trailing LF', 'value' => "$a\n"],
        'a_trailing_crlf' => ['of' => 'rrn-male-1983', 'how' => 'trailing CRLF', 'value' => "$a\r\n"],
        'a_leading_newline' => ['of' => 'rrn-male-1983', 'how' => 'leading LF', 'value' => "\n$a"],
        // A wrong check digit: the last digit plus one, modulo ten.
        'a_wrong_check' => [
            'of' => 'rrn-male-1983',
            'how' => 'last check digit plus one, modulo ten',
            'value' => substr($a, 0, 10) . (string)(($lastDigit + 1) % 10),
        ],
    ];
}

/** Replaces { "$number": key }, { "$spec": key } and { "$gen": name } by their literal, recursively. */
function resolve(mixed $value, array $registry): mixed
{
    if (!is_array($value)) {
        return $value;
    }
    if (array_key_exists('$number', $value)) {
        return $registry['numbers'][$value['$number']]['value'];
    }
    if (array_key_exists('$spec', $value)) {
        $entry = $registry['numbers'][$value['$spec']];

        return ['birthday' => $entry['birthday'], 'sequence' => $entry['sequence'], 'type' => $entry['type']];
    }
    if (array_key_exists('$gen', $value)) {
        return $registry['derived'][$value['$gen']]['value'];
    }

    return array_map(fn(mixed $item) => resolve($item, $registry), $value);
}

//----------------------------------------------------------------------------------------------------------------------
// Cases

function run(string $fn, string $id, mixed $input): mixed
{
    return match ($fn) {
        'clean' => clean($input),
        'format' => result(fn() => H::format($input)),
        'isValid' => result(fn() => H::isValid($input)),
        'inspect' => inspect($input),
        'create' => create($input),
        'construct' => construct($input),
        default => throw new InvalidArgumentException("unknown fn $fn in case $id"),
    };
}

/** Resolves a case's input and runs it: one self-contained fixture entry. */
function emit(array $case, string $id, mixed $input, array $registry): array
{
    $input = resolve($input, $registry);

    return ['id' => $id, 'input' => $input, 'out' => run($case['fn'], $id, $input)];
}

function clean(array $input): array
{
    $mode = $input['mode'];
    $pattern = match ($mode) {
        'separators' => DEFAULT_PATTERN,
        'non_digits' => '/\D/',
        default => (string)preg_replace('/^pattern:/', '', $mode),
    };

    return result(fn() => H::clean($input['value'], $pattern));
}

/** Every getter on one number, clean or dirty. */
function inspect(array|string $input): array
{
    $machine = H::clean(is_array($input) ? $input['value'] : $input);

    return [
        'machineFormat' => $machine,
        'isValid' => result(fn() => H::isValid($machine)),
        'birthday' => result(fn() => H::getBirthday($machine)),
        'birthYear' => result(fn() => H::getBirthYear($machine)),
        'birthMonth' => result(fn() => H::getBirthMonth($machine)),
        'birthDayOfMonth' => result(fn() => H::getBirthDayOfMonth($machine)),
        'checkDigits' => result(fn() => H::getCheckDigits($machine)),
        'gender' => result(fn() => H::getGender($machine)),
        'sequenceNumber' => result(fn() => H::getSequenceNumber($machine)),
        'type' => result(fn() => H::getType($machine)),
        'isBis' => result(fn() => H::isBis($machine)),
        'isKnownBirthday' => result(fn() => H::isKnownBirthday($machine)),
        'isRijksregisternummer' => result(fn() => H::isRijksregisternummer($machine)),
        'isSelfAssigned' => result(fn() => H::isSelfAssigned($machine)),
        'humanFormat' => result(fn() => H::format($machine)),
    ];
}

/** Both create() methods and computeCheckDigits() on one input. */
function create(array $input): array
{
    $birthday = $input['birthday'];
    $sequence = $input['sequence'];
    $type = $input['type'] ?? H::TYPE_RIJKSREGISTERNUMMER;

    $helper = result(fn() => H::create($birthday, $sequence, $type));
    if (array_key_exists('value', $helper)) {
        $helper['isValid'] = result(fn() => H::isValid($helper['value']));
    }

    return [
        'helper' => $helper,
        'object' => result(fn() => (string)R::create($birthday, $sequence, $type)),
        'checkDigits' => result(fn() => H::computeCheckDigits($birthday, $sequence, $type)),
    ];
}

/** The object constructor on one value, clean or dirty, with the default or a given pattern. */
function construct(array|string|null $input): array
{
    $value = is_array($input) ? $input['value'] : $input;
    $pattern = is_array($input) ? ($input['pattern'] ?? DEFAULT_PATTERN) : DEFAULT_PATTERN;

    return result(function () use ($value, $pattern) {
        $object = new R($value, $pattern);

        return ['machineFormat' => $object->machineFormat(), 'humanFormat' => $object->humanFormat(), 'toString' => (string)$object];
    });
}

//----------------------------------------------------------------------------------------------------------------------
// Output

/**
 * Runs $fn. A success is { ok: true, value, warnings: [...] }; a throw is { ok: false, error, message, warnings }.
 * PHP warnings are collected, never printed.
 */
function attempt(callable $fn): array
{
    $warnings = [];
    set_error_handler(static function (int $severity, string $message) use (&$warnings): bool {
        $warnings[] = [
            'severity' => match ($severity) {
                E_WARNING, E_CORE_WARNING, E_COMPILE_WARNING, E_USER_WARNING => 'warning',
                E_NOTICE, E_USER_NOTICE => 'notice',
                E_DEPRECATED, E_USER_DEPRECATED => 'deprecated',
                default => (string)$severity,
            },
            'message' => $message,
        ];

        return true;
    });

    try {
        return ['ok' => true, 'value' => $fn(), 'warnings' => $warnings];
    } catch (Throwable $e) {
        return ['ok' => false, 'error' => get_class($e), 'message' => $e->getMessage(), 'warnings' => $warnings];
    } finally {
        restore_error_handler();
    }
}

/** The same as a fixture value: { value } or { error, message }, plus { warnings } when PHP warned. */
function result(callable $fn): array
{
    $attempt = attempt($fn);
    if (!$attempt['ok']) {
        return warnings_of($attempt) + ['error' => $attempt['error'], 'message' => $attempt['message']];
    }

    return warnings_of($attempt) + ['value' => $attempt['value']];
}

function warnings_of(array $attempt): array
{
    return $attempt['warnings'] === [] ? [] : ['warnings' => $attempt['warnings']];
}

/** @param array<string, string> $versions */
function provenance(array $versions): array
{
    return ['generated_by' => ['generator' => GENERATOR, 'php' => PHP_VERSION, 'packages' => $versions]];
}

function write(string $path, array $data): void
{
    file_put_contents($path, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");
}
