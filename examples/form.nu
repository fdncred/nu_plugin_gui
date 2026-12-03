# `demo form`. Load it with `use examples/form.nu *`, or every demo with
# `use examples/demos.nu *`.

use common.nu [show]

# A sign-in form. Submit returns every field's value.
export def "demo form" [] {
    gui label 'Sign in' --size h2
    | gui form [
        (gui textbox --id name --label Name --placeholder 'Ada Lovelace')
        (gui textbox --id pass --label Password --password)
        (gui select [admin user guest] --id role --label Role --selected 1)
    ]
    | gui checkbox 'Remember me' --id remember
    | gui row [
        (gui button 'Sign in' --variant primary {|s|
            if ($s.values.name | is-empty) {
                {action: notify, message: 'Name is empty', level: warning}
            } else {
                {action: submit}
            }
        })
        (gui button Cancel {|| {action: quit} })
    ]
    | show 'Sign in' false null
    | get values
}
